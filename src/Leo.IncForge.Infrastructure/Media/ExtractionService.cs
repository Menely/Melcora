namespace Leo.IncForge.Infrastructure.Media;

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Entities;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализация извлечения потоков из медиафайлов с помощью ffmpeg.
/// </summary>
/// <param name="processRunner">Запускатель внешних процессов.</param>
/// <param name="binaryLocator">Поиск исполняемых файлов инструментов.</param>
/// <param name="logger">Журнал выполнения.</param>
public sealed class ExtractionService(
    IProcessRunner processRunner,
    IBinaryLocator binaryLocator,
    ILogger<ExtractionService> logger) : IExtractionService
{
    /// <summary>
    /// Таймаут запроса списка потоков через ffprobe.
    /// </summary>
    private static readonly TimeSpan ProbeTimeout = TimeSpan.FromSeconds(60);

    /// <summary>
    /// Таймаут одной операции извлечения.
    /// </summary>
    private static readonly TimeSpan ExtractionTimeout = TimeSpan.FromHours(2);

    /// <summary>
    /// Максимальная длина текста ошибки, возвращаемого в интерфейс.
    /// </summary>
    private const int MaxErrorTextLength = 2000;

    /// <inheritdoc />
    public async Task<IReadOnlyList<ExtractionResult>> ExtractAsync(
        IEnumerable<ExtractionJob> jobs,
        IProgress<ExtractionProgress>? progress = null,
        CancellationToken cancellationToken = default)
    {
        List<ExtractionJob> jobsList = jobs.ToList();
        logger.LogInformation("Начало массового извлечения. Количество заданий: {Count}", jobsList.Count);

        List<ExtractionResult> results = new(jobsList.Count);

        string ffmpegPath;
        try
        {
            ffmpegPath = binaryLocator.GetFfmpegPath();
        }
        catch (Exception ex) when (ex is FileNotFoundException or DirectoryNotFoundException)
        {
            logger.LogError(ex, "FFmpeg не найден. Прерывание извлечения.");

            foreach (ExtractionJob job in jobsList)
            {
                results.Add(new ExtractionResult(
                    job.Id,
                    false,
                    "FFmpeg не найден. Проверьте наличие папки tools/ffmpeg рядом с программой."));
            }

            return results;
        }

        int completedCount = 0;

        foreach (ExtractionJob job in jobsList)
        {
            cancellationToken.ThrowIfCancellationRequested();

            try
            {
                results.Add(await ProcessJobAsync(
                    job,
                    ffmpegPath,
                    progress,
                    completedCount,
                    cancellationToken).ConfigureAwait(false));
            }
            catch (OperationCanceledException)
            {
                throw;
            }
            catch (Exception ex)
            {
                logger.LogError(
                    ex,
                    "Критическая ошибка при извлечении потоков из {File}",
                    Path.GetFileName(job.InputFilePath));

                results.Add(new ExtractionResult(job.Id, false, ex.Message));
            }

            completedCount++;
            progress?.Report(new ExtractionProgress(
                job.Id,
                Path.GetFileNameWithoutExtension(job.InputFilePath),
                100.0,
                completedCount));
        }

        return results;
    }

    /// <summary>
    /// Обрабатывает одно задание на извлечение.
    /// </summary>
    private async Task<ExtractionResult> ProcessJobAsync(
        ExtractionJob job,
        string ffmpegPath,
        IProgress<ExtractionProgress>? progress,
        int completedJobs,
        CancellationToken cancellationToken)
    {
        if (!File.Exists(job.InputFilePath))
        {
            return new ExtractionResult(job.Id, false, $"Файл не найден: {job.InputFilePath}");
        }

        string baseName = Path.GetFileNameWithoutExtension(job.InputFilePath);

        if (!TryPrepareOutputDirectory(job, baseName, out string outputDir, out ExtractionResult? failure))
        {
            return failure!;
        }

        string ffprobePath = binaryLocator.GetFfprobePath();
        List<StreamInfo> streams = await GetStreamsAsync(job.InputFilePath, ffprobePath, cancellationToken)
            .ConfigureAwait(false);

        IReadOnlyList<StreamInfo> targets = SelectStreams(job, streams);

        if (targets.Count == 0)
        {
            return new ExtractionResult(
                job.Id,
                false,
                "Не найдено ни одного потока, соответствующего выбранным параметрам извлечения.");
        }

        List<string> args = BuildFfmpegArguments(job, baseName, outputDir, targets, out List<string> expectedOutputs);

        ProcessRunResult processResult;
        try
        {
            processResult = await RunFfmpegAsync(
                    ffmpegPath,
                    args,
                    job,
                    baseName,
                    progress,
                    completedJobs,
                    cancellationToken)
                .ConfigureAwait(false);
        }
        catch (TimeoutException ex)
        {
            logger.LogError(ex, "Превышено время извлечения потоков из файла {File}", baseName);
            return new ExtractionResult(job.Id, false, ex.Message);
        }

        return ValidateExtractionResult(job, baseName, processResult, expectedOutputs);
    }

    /// <summary>
    /// Готовит каталог назначения для результатов задания.
    /// </summary>
    private static bool TryPrepareOutputDirectory(
        ExtractionJob job,
        string baseName,
        out string outputDirectory,
        out ExtractionResult? failure)
    {
        outputDirectory = job.OutputDirectory;
        failure = null;

        if (!OutputPathHelper.TryEnsureDirectory(outputDirectory, out string? error))
        {
            failure = new ExtractionResult(job.Id, false, error!);
            return false;
        }

        if (!job.CreateSubfolder)
        {
            return true;
        }

        outputDirectory = Path.Combine(job.OutputDirectory, baseName);

        if (!OutputPathHelper.TryEnsureDirectory(outputDirectory, out error))
        {
            failure = new ExtractionResult(job.Id, false, error!);
            return false;
        }

        return true;
    }

    /// <summary>
    /// Формирует список аргументов ffmpeg: отдельный выходной файл на каждый поток.
    /// </summary>
    private static List<string> BuildFfmpegArguments(
        ExtractionJob job,
        string baseName,
        string outputDirectory,
        IReadOnlyList<StreamInfo> targets,
        out List<string> expectedOutputs)
    {
        List<string> args =
        [
            "-nostdin",
            "-hide_banner",
            "-loglevel", "error",
            "-y",
            "-i", OutputPathHelper.EnsureRooted(job.InputFilePath)
        ];

        expectedOutputs = new List<string>(targets.Count);

        foreach (StreamInfo stream in targets)
        {
            string extension = ResolveExtension(stream, job.PackToContainers);
            string suffix = targets.Count > 1
                ? $"_{stream.Index.ToString(CultureInfo.InvariantCulture)}"
                : string.Empty;

            string outputPath = Path.Combine(
                outputDirectory,
                $"{baseName}_{stream.Kind}{suffix}.{extension}");

            args.Add("-map");
            args.Add($"0:{stream.Index}");

            // Спецификатор потока нулевой: у каждого выходного файла ровно один поток.
            // Нумерация по номеру выхода приводила к тому, что копирование применялось
            // только к первому файлу, а остальные перекодировались.
            args.Add($"-c:{stream.Kind}:0");
            args.Add("copy");

            args.Add(OutputPathHelper.EnsureRooted(outputPath));

            expectedOutputs.Add(outputPath);
        }

        return args;
    }

    /// <summary>
    /// Запускает ffmpeg для одного задания извлечения.
    /// </summary>
    private Task<ProcessRunResult> RunFfmpegAsync(
        string ffmpegPath,
        List<string> args,
        ExtractionJob job,
        string baseName,
        IProgress<ExtractionProgress>? progress,
        int completedJobs,
        CancellationToken cancellationToken)
    {
        // FFmpeg для копирования потоков работает быстро, поэтому точный процент
        // не разбирается: задание отмечается как наполовину выполненное.
        void ReportProgress(string line) => progress?.Report(
            new ExtractionProgress(job.Id, baseName, 50.0, completedJobs));

        return processRunner.RunAsync(
            ffmpegPath,
            args,
            cancellationToken,
            onOutputReceived: ReportProgress,
            timeout: ExtractionTimeout);
    }

    /// <summary>
    /// Проверяет результат выполнения ffmpeg и наличие созданных файлов.
    /// </summary>
    private ExtractionResult ValidateExtractionResult(
        ExtractionJob job,
        string baseName,
        ProcessRunResult processResult,
        List<string> expectedOutputs)
    {
        if (!processResult.IsSuccess)
        {
            string errorText = OutputPathHelper.Truncate(processResult.StandardError, MaxErrorTextLength);

            logger.LogError("Ошибка извлечения для {File}: {Error}", baseName, errorText);

            return new ExtractionResult(job.Id, false, errorText);
        }

        List<string> missing = expectedOutputs.Where(path => !File.Exists(path)).ToList();

        if (missing.Count > 0)
        {
            return new ExtractionResult(
                job.Id,
                false,
                "FFmpeg завершился без ошибки, но следующие файлы не созданы: " +
                string.Join(", ", missing.Select(Path.GetFileName)));
        }

        logger.LogInformation(
            "Извлечение успешно для: {File} ({Count} потоков)",
            baseName,
            expectedOutputs.Count);

        return new ExtractionResult(job.Id, true);
    }

    /// <summary>
    /// Отбирает потоки, подлежащие извлечению, с учётом флагов задания
    /// и явного выбора пользователя.
    /// </summary>
    private static IReadOnlyList<StreamInfo> SelectStreams(ExtractionJob job, IReadOnlyList<StreamInfo> streams)
    {
        bool selectionIsEmpty = job.SelectedStreams is null or { Count: 0 };
        HashSet<int>? selectedIndices = job.SelectedStreams is null
            ? null
            : [.. job.SelectedStreams];

        return streams
            .Where(stream => IsRequestedType(job, stream.Kind))
            .Where(stream => selectionIsEmpty || selectedIndices!.Contains(stream.Index))
            .OrderBy(stream => stream.Index)
            .ToList();
    }

    /// <summary>
    /// Определяет, соответствует ли тип потока включённым в задании флагам.
    /// </summary>
    private static bool IsRequestedType(ExtractionJob job, string kind) => kind switch
    {
        "v" => job.ExtractVideo,
        "a" => job.ExtractAudio,
        "s" => job.ExtractSubtitles,
        "t" => job.ExtractFonts,
        _ => false
    };

    /// <summary>
    /// Определяет расширение выходного файла для потока.
    /// </summary>
    private static string ResolveExtension(StreamInfo stream, bool packToContainers) => stream.Kind switch
    {
        "v" => packToContainers ? "mp4" : GetRawVideoExtension(stream.Codec),
        "a" => GetAudioExtension(stream.Codec, packToContainers),
        "s" => "mks",
        "t" => "ttf",
        _ => "mkv"
    };

    /// <summary>
    /// Возвращает расширение «сырого» видеопотока.
    /// Для кодеков, которым не соответствует ни один контейнер, используется mkv:
    /// elementary-контейнер ffmpeg не может записать содержимое произвольного потока.
    /// </summary>
    private static string GetRawVideoExtension(string codec) => codec.ToLowerInvariant() switch
    {
        "h264" or "avc" => "h264",
        "mjpeg" => "mjpeg",
        "png" => "png",
        _ => "mkv"
    };

    /// <summary>
    /// Возвращает расширение аудиопотока.
    /// </summary>
    private static string GetAudioExtension(string codec, bool packToContainers)
    {
        if (codec.Equals("aac", StringComparison.OrdinalIgnoreCase))
        {
            // AAC всегда упаковывается в m4a — иначе ffmpeg не найдёт муксер.
            return "m4a";
        }

        string direct = codec.ToLowerInvariant() switch
        {
            "flac" => "flac",
            "mp3" => "mp3",
            "opus" => "opus",
            "vorbis" => "ogg",
            "ac3" => "ac3",
            "eac3" => "eac3",
            "dts" => "dts",
            "truehd" => "thd",
            "alac" => "m4a",
            "pcm_s16le" or "pcm_s24le" or "pcm_s32le" or "pcm_f32le" => "wav",
            _ => string.Empty
        };

        if (!string.IsNullOrEmpty(direct))
        {
            return direct;
        }

        // Поток с неизвестным кодеком извлекается в контейнер, который понимает любой кодек.
        return packToContainers ? "m4a" : "mka";
    }

    /// <summary>
    /// Запрашивает у ffprobe список потоков файла одним вызовом процесса.
    /// </summary>
    private async Task<List<StreamInfo>> GetStreamsAsync(
        string inputFilePath,
        string ffprobePath,
        CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();

        List<StreamInfo> streams = [];
        List<string> args =
        [
            "-v", "error",
            "-show_entries", "stream=index,codec_name,codec_type",
            "-of", "csv=p=0",
            OutputPathHelper.EnsureRooted(inputFilePath)
        ];

        try
        {
            ProcessRunResult result = await processRunner.RunAsync(
                ffprobePath,
                args,
                cancellationToken,
                timeout: ProbeTimeout).ConfigureAwait(false);

            if (!result.IsSuccess)
            {
                logger.LogWarning(
                    "ffprobe не смог прочитать потоки для {File}: {Err}",
                    Path.GetFileName(inputFilePath),
                    result.StandardError);

                return streams;
            }

            foreach (string line in result.StandardOutput.Split('\n', StringSplitOptions.RemoveEmptyEntries))
            {
                string[] parts = line.Trim().TrimEnd('\r').Split(',');

                if (parts.Length >= 3
                    && int.TryParse(parts[0], NumberStyles.Integer, CultureInfo.InvariantCulture, out int index))
                {
                    string? kind = MapCodecTypeToKind(parts[2].Trim());
                    if (kind is not null)
                    {
                        streams.Add(new StreamInfo(index, kind, parts[1].Trim().ToLowerInvariant()));
                    }
                }
            }
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (TimeoutException)
        {
            logger.LogWarning(
                "Истекло время ожидания ffprobe при запросе потоков для {File}",
                Path.GetFileName(inputFilePath));
        }

        return streams;
    }

    /// <summary>
    /// Преобразует тип потока ffprobe в внутренний классификатор (v/a/s/t).
    /// </summary>
    private static string? MapCodecTypeToKind(string codecType) => codecType.ToLowerInvariant() switch
    {
        "video" => "v",
        "audio" => "a",
        "subtitle" => "s",
        "attachment" or "data" => "t",
        _ => null
    };

    /// <inheritdoc />
    public async Task<IReadOnlyList<MediaStreamInfo>> GetMediaInfoAsync(
        string filePath,
        CancellationToken cancellationToken = default)
    {
        List<MediaStreamInfo> resultStreams = [];

        try
        {
            string ffprobePath = binaryLocator.GetFfprobePath();

            List<string> args =
            [
                "-v", "quiet",
                "-print_format", "json",
                "-show_streams",
                OutputPathHelper.EnsureRooted(filePath)
            ];

            ProcessRunResult result = await processRunner.RunAsync(
                ffprobePath,
                args,
                cancellationToken,
                timeout: ProbeTimeout).ConfigureAwait(false);

            if (!result.IsSuccess || string.IsNullOrWhiteSpace(result.StandardOutput))
            {
                return resultStreams;
            }

            using JsonDocument document = JsonDocument.Parse(result.StandardOutput);

            if (!document.RootElement.TryGetProperty("streams", out JsonElement streamsElement)
                || streamsElement.ValueKind != JsonValueKind.Array)
            {
                return resultStreams;
            }

            foreach (JsonElement stream in streamsElement.EnumerateArray())
            {
                int index = JsonValueHelper.GetInt32(stream, "index", -1);
                if (index < 0)
                {
                    continue;
                }

                resultStreams.Add(new MediaStreamInfo
                {
                    Index = index,
                    Type = JsonValueHelper.GetString(stream, "codec_type").ToLowerInvariant(),
                    Codec = JsonValueHelper.GetString(stream, "codec_name"),
                    CodecLongName = JsonValueHelper.GetString(stream, "codec_long_name"),
                    Profile = JsonValueHelper.GetString(stream, "profile"),
                    Width = JsonValueHelper.GetInt32(stream, "width"),
                    Height = JsonValueHelper.GetInt32(stream, "height"),
                    Channels = JsonValueHelper.GetInt32(stream, "channels"),
                    Language = JsonValueHelper.GetTag(stream, "language"),
                    Filename = JsonValueHelper.GetTag(stream, "filename"),
                    Title = JsonValueHelper.GetTag(stream, "title")
                });
            }
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (Exception ex)
        {
            logger.LogWarning(
                ex,
                "Ошибка при получении информации о потоках для файла {File}",
                Path.GetFileName(filePath));
        }

        return resultStreams;
    }

    /// <summary>
    /// Сведения о потоке медиафайла.
    /// </summary>
    /// <param name="Index">Абсолютный индекс потока в контейнере.</param>
    /// <param name="Kind">Тип потока в терминах ffmpeg: v, a, s, t.</param>
    /// <param name="Codec">Имя кодека в нижнем регистре.</param>
    private readonly record struct StreamInfo(int Index, string Kind, string Codec);
}