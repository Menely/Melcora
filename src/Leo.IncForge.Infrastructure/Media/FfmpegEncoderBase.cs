namespace Leo.IncForge.Infrastructure.Media;

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Entities;

using Microsoft.Extensions.Logging;

/// <summary>
/// Базовый класс кодировщиков на базе ffmpeg.
/// Содержит общий каркас запуска процесса: определение длительности,
/// запуск, разбор прогресса, проверку результата и формирование сообщения об ошибке.
/// </summary>
public abstract class FfmpegEncoderBase(
    IBinaryLocator binaryLocator,
    IProcessRunner processRunner,
    ILogger logger)
{
    /// <summary>
    /// Максимальная длительность одной операции кодирования.
    /// Предохраняет приложение от зависшего процесса ffmpeg.
    /// </summary>
    protected static readonly TimeSpan EncodingTimeout = TimeSpan.FromHours(6);

    /// <summary>
    /// Таймаут запроса метаданных исходного файла (ffprobe).
    /// </summary>
    protected static readonly TimeSpan ProbeTimeout = TimeSpan.FromSeconds(60);

    /// <summary>
    /// Максимальная длина текста ошибки, возвращаемого в интерфейс.
    /// </summary>
    private const int MaxErrorTextLength = 2000;

    /// <summary>
    /// Локатор внешних инструментов.
    /// </summary>
    protected IBinaryLocator BinaryLocator { get; } = binaryLocator;

    /// <summary>
    /// Запускатель внешних процессов.
    /// </summary>
    protected IProcessRunner ProcessRunner { get; } = processRunner;

    /// <summary>
    /// Логгер кодировщика.
    /// </summary>
    protected ILogger Logger { get; } = logger;

    /// <summary>
    /// Короткое имя инструмента для сообщений журнала.
    /// </summary>
    protected abstract string ToolName { get; }

    /// <summary>
    /// Выполняет конвертацию файла.
    /// </summary>
    /// <param name="job">Описание задания.</param>
    /// <param name="progress">Источник прогресса.</param>
    /// <param name="cancellationToken">Токен отмены.</param>
    /// <returns>Результат конвертации.</returns>
    public async Task<ConversionResult> EncodeAsync(
        ConversionJob job,
        IProgress<ConversionProgress> progress,
        CancellationToken cancellationToken)
    {
        ConversionResult? preparationFailure = ValidateJob(job);
        if (preparationFailure is not null)
        {
            return preparationFailure;
        }

        if (!TryGetFfmpegPath(job.Id, out string ffmpegPath, out ConversionResult? toolFailure))
        {
            return toolFailure!;
        }

        string outputPath = BuildOutputPath(job);
        List<string> arguments = BuildFfmpegArguments(job, outputPath);

        TimeSpan sourceDuration = await GetSourceDurationAsync(job.InputFilePath, cancellationToken)
            .ConfigureAwait(false);

        Stopwatch stopwatch = Stopwatch.StartNew();

        ProcessRunResult result;
        try
        {
            result = await ProcessRunner.RunAsync(
                executablePath: ffmpegPath,
                arguments: arguments,
                cancellationToken: cancellationToken,
                onOutputReceived: line => ReportProgress(progress, job, line, sourceDuration),
                timeout: EncodingTimeout).ConfigureAwait(false);
        }
        catch (TimeoutException ex)
        {
            stopwatch.Stop();
            Logger.LogError(ex, "Превышено время кодирования файла {File}", job.InputFilePath);
            return ConversionResult.Failure(job.Id, ex.Message, stopwatch.Elapsed);
        }

        stopwatch.Stop();

        return ValidateResult(job, outputPath, result, stopwatch.Elapsed, progress);
    }

    /// <summary>
    /// Проверяет исходный файл и доступность каталога назначения.
    /// </summary>
    /// <returns>Описание ошибки либо <c>null</c>, если задание можно выполнять.</returns>
    private ConversionResult? ValidateJob(ConversionJob job)
    {
        if (!File.Exists(job.InputFilePath))
        {
            return ConversionResult.Failure(
                job.Id,
                $"Исходный файл не найден: {job.InputFilePath}",
                TimeSpan.Zero);
        }

        if (!OutputPathHelper.TryEnsureDirectory(job.OutputDirectory, out string? directoryError))
        {
            return ConversionResult.Failure(job.Id, directoryError!, TimeSpan.Zero);
        }

        return null;
    }

    /// <summary>
    /// Определяет путь к исполняемому файлу ffmpeg.
    /// </summary>
    private bool TryGetFfmpegPath(Guid jobId, out string path, out ConversionResult? failure)
    {
        try
        {
            path = BinaryLocator.GetFfmpegPath();
            failure = null;
            return true;
        }
        catch (Exception ex) when (ex is FileNotFoundException or DirectoryNotFoundException)
        {
            Logger.LogWarning(ex, "FFmpeg не найден для задания {JobId}", jobId);

            path = string.Empty;
            failure = ConversionResult.Failure(
                jobId,
                "FFmpeg не найден. Проверьте наличие папки tools/ffmpeg рядом с программой.",
                TimeSpan.Zero);

            return false;
        }
    }

    /// <summary>
    /// Преобразует строку вывода ffmpeg в отчёт о прогрессе.
    /// </summary>
    private void ReportProgress(
        IProgress<ConversionProgress> progress,
        ConversionJob job,
        string line,
        TimeSpan sourceDuration)
    {
        double percent = ParseFfmpegProgress(line, sourceDuration);

        if (percent < 0)
        {
            return;
        }

        progress.Report(new ConversionProgress(
            JobId: job.Id,
            FileName: Path.GetFileName(job.InputFilePath),
            PercentComplete: percent,
            CompletedJobs: 0,
            TotalJobs: 1));
    }

    /// <summary>
    /// Проверяет результат выполнения и наличие выходного файла.
    /// </summary>
    private ConversionResult ValidateResult(
        ConversionJob job,
        string outputPath,
        ProcessRunResult result,
        TimeSpan elapsed,
        IProgress<ConversionProgress> progress)
    {
        if (!result.IsSuccess)
        {
            string errorText = OutputPathHelper.Truncate(
                ExtractMeaningfulError(result.StandardError),
                MaxErrorTextLength);

            return ConversionResult.Failure(
                job.Id,
                $"{ToolName} завершился с кодом {result.ExitCode}: {errorText}",
                elapsed);
        }

        // Процесс может завершиться с кодом 0, не создав результат.
        if (!File.Exists(outputPath))
        {
            return ConversionResult.Failure(
                job.Id,
                $"{ToolName} завершился без ошибки, но файл результата не создан: {outputPath}",
                elapsed);
        }

        progress.Report(new ConversionProgress(
            JobId: job.Id,
            FileName: Path.GetFileName(job.InputFilePath),
            PercentComplete: 100,
            CompletedJobs: 1,
            TotalJobs: 1));

        return ConversionResult.Success(job.Id, outputPath, elapsed);
    }

    /// <summary>
    /// Строит путь выходного файла.
    /// </summary>
    protected abstract string BuildOutputPath(ConversionJob job);

    /// <summary>
    /// Формирует список аргументов ffmpeg для задания.
    /// </summary>
    /// <param name="job">Описание задания.</param>
    /// <param name="outputPath">Путь выходного файла.</param>
    /// <returns>Список аргументов командной строки.</returns>
    protected abstract List<string> BuildFfmpegArguments(ConversionJob job, string outputPath);

    /// <summary>
    /// Определяет длительность исходного файла для расчёта прогресса.
    /// </summary>
    private async Task<TimeSpan> GetSourceDurationAsync(
        string inputFilePath,
        CancellationToken cancellationToken)
    {
        try
        {
            string ffprobePath = BinaryLocator.GetFfprobePath();

            List<string> args =
            [
                "-v", "error",
                "-show_entries", "format=duration",
                "-of", "csv=p=0",
                OutputPathHelper.EnsureRooted(inputFilePath)
            ];

            ProcessRunResult result = await ProcessRunner.RunAsync(
                executablePath: ffprobePath,
                arguments: args,
                cancellationToken: cancellationToken,
                timeout: ProbeTimeout).ConfigureAwait(false);

            if (result.IsSuccess
                && double.TryParse(
                    result.StandardOutput.Trim(),
                    NumberStyles.Float,
                    CultureInfo.InvariantCulture,
                    out double seconds)
                && seconds > 0)
            {
                return TimeSpan.FromSeconds(seconds);
            }
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (TimeoutException)
        {
            Logger.LogWarning("Истекло время ожидания ffprobe для файла '{File}'.", inputFilePath);
        }
        catch (Exception ex)
        {
            Logger.LogDebug(ex, "Не удалось получить длительность файла '{File}'.", inputFilePath);
        }

        return TimeSpan.Zero;
    }

    /// <summary>
    /// Разбирает процент выполнения из строки вывода ffmpeg вида «time=HH:MM:SS.ms».
    /// </summary>
    /// <param name="line">Строка вывода процесса.</param>
    /// <param name="totalDuration">Длительность исходного файла.</param>
    /// <returns>Процент выполнения от 0 до 100 либо -1, если строка не содержит прогресса.</returns>
    internal static double ParseFfmpegProgress(string line, TimeSpan totalDuration)
    {
        if (totalDuration <= TimeSpan.Zero)
        {
            return -1;
        }

        int timeIndex = line.IndexOf("time=", StringComparison.Ordinal);
        if (timeIndex < 0)
        {
            return -1;
        }

        // После «time=» ожидается ровно 11 символов: ЧЧ:ММ:СС.мс
        int start = timeIndex + 5;
        if (line.Length < start + 11)
        {
            return -1;
        }

        string timeStr = line.Substring(start, 11);

        if (!TimeSpan.TryParseExact(
                timeStr,
                @"hh\:mm\:ss\.ff",
                CultureInfo.InvariantCulture,
                out TimeSpan current))
        {
            return -1;
        }

        double percent = current.TotalSeconds / totalDuration.TotalSeconds * 100.0;

        return Math.Clamp(percent, 0, 100);
    }

    /// <summary>
    /// Выделяет содержательную часть вывода ffmpeg, отбрасывая баннер и прогресс.
    /// </summary>
    private static string ExtractMeaningfulError(string standardError)
    {
        if (string.IsNullOrWhiteSpace(standardError))
        {
            return "Подробности отсутствуют.";
        }

        IEnumerable<string> lines = standardError
            .Split('\n', StringSplitOptions.RemoveEmptyEntries)
            .Select(line => line.TrimEnd('\r'))
            .Where(line =>
                !string.IsNullOrWhiteSpace(line)
                && !line.Contains("frame=", StringComparison.Ordinal)
                && !line.StartsWith("Press [q]", StringComparison.Ordinal));

        string meaningful = string.Join(Environment.NewLine, lines.Reverse().Take(12));
        return string.IsNullOrWhiteSpace(meaningful) ? standardError : meaningful;
    }
}