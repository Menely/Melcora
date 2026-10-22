using System.Net.Http;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Xml.Linq;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Models;

using Microsoft.Extensions.Logging;

namespace Leo.IncForge.Infrastructure.Streaming;

/// <summary>
/// Реализация сервиса загрузки медиаконтента через внешний инструмент yt-dlp.
/// Запускает процесс yt-dlp, парсирует его стандартный вывод в реальном времени
/// и публикует обновления прогресса (процент, скорость, ETA) через IProgress.
/// </summary>
public sealed class YtdlpService(
    IBinaryLocator binaryLocator,
    IProcessRunner processRunner,
    ILogger<YtdlpService> logger,
    IAppPaths appPaths) : IYtdlpService
{
    private static readonly Regex ProgressRegex = new(
        pattern: """
    \[download\]\s+(?<percent>[\d.]+)%\s+of\s+(?<size>[~]?\s*[\d.]+[a-zA-Z]+)\s
    +at\s+(?<speed>[\d.]+\w+/s).*?ETA\s+(?<eta>[\d:]+)
    """,
        options: RegexOptions.Compiled);

    private static readonly Regex PercentOnlyRegex = new(
        pattern: @"\[download\]\s+(?<percent>[\d.]+)%",
        options: RegexOptions.Compiled);

    /// <summary>
    /// Максимальная длина сообщения об ошибке, возвращаемого в интерфейс.
    /// </summary>
    private const int MaxErrorTextLength = 2000;

    /// <summary>
    /// Форматы аудио, поддерживаемые yt-dlp для конвертации.
    /// Используются для проверки значения, приходящего из настроек.
    /// </summary>
    private static readonly HashSet<string> AllowedAudioFormats = new(StringComparer.OrdinalIgnoreCase)
    {
        "mp3", "m4a", "opus", "flac", "wav", "vorbis", "aac", "alac", "wma"
    };

    /// <summary>
    /// Общий экземпляр HttpClient для всех HTTP-запросов к манифестам (MPD, M3U8, ISM).
    /// Создание HttpClient на каждый вызов приводит к истощению пула сокетов (socket exhaustion).
    /// </summary>
    private static readonly HttpClient _httpClient = CreateHttpClient();

    /// <summary>
    /// Создаёт и настраивает единственный экземпляр HttpClient.
    /// </summary>
    private static HttpClient CreateHttpClient()
    {
        HttpClient client = new();
        client.DefaultRequestHeaders.UserAgent.ParseAdd(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 " +
            "(KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36");
        return client;
    }

    private readonly IBinaryLocator _binaryLocator = binaryLocator;
    private readonly IProcessRunner _processRunner = processRunner;
    private readonly ILogger<YtdlpService> _logger = logger;
    private readonly IAppPaths appPaths = appPaths;

    /// <summary>
    /// Создаёт для yt-dlp изолированную папку с ffmpeg/ffprobe,
    /// чтобы внешний процесс не зависел от системного PATH.
    /// </summary>
    /// <param name="ffmpegDir">Каталог с оригинальным ffmpeg.</param>
    /// <param name="ffmpegExe">Путь к исполняемому файлу ffmpeg.</param>
    /// <param name="ffprobeExe">Путь к исполняемому файлу ffprobe.</param>
    /// <returns>Каталог для передачи в <c>--ffmpeg-location</c>.</returns>
private string PrepareFfmpegShimFolder(string ffmpegDir, string ffmpegExe, string ffprobeExe)
    {
    string fallback = ffmpegDir;

    // Шимы создаются во временном каталоге программы, а не рядом с ffmpeg:
    // папка tools поставляется как есть, и запись в неё загрязняла бы
    // дистрибутив и ломалась бы на носителе, открытом только для чтения.
    string shimFolder = Path.Combine(appPaths.TempDirectory, "yt-dlp-shim");

        try
        {
            Directory.CreateDirectory(shimFolder);

            string stdFfmpeg = OperatingSystem.IsWindows() ? "ffmpeg.exe" : "ffmpeg";
            string stdFfprobe = OperatingSystem.IsWindows() ? "ffprobe.exe" : "ffprobe";

            LinkOrCopy(shimFolder, stdFfmpeg, ffmpegExe);
            LinkOrCopy(shimFolder, stdFfprobe, ffprobeExe);

            string actualFfmpeg = Path.GetFileName(ffmpegExe);
            if (!actualFfmpeg.Equals(stdFfmpeg, StringComparison.OrdinalIgnoreCase))
            {
                LinkOrCopy(shimFolder, actualFfmpeg, ffmpegExe);
            }

            string actualFfprobe = Path.GetFileName(ffprobeExe);
            if (!actualFfprobe.Equals(stdFfprobe, StringComparison.OrdinalIgnoreCase))
            {
                LinkOrCopy(shimFolder, actualFfprobe, ffprobeExe);
            }

            return shimFolder;
        }
        catch (Exception ex)
        {
            _logger.LogWarning(
                ex,
                "Не удалось подготовить папку yt-dlp-shim (возможно, каталог защищён от записи). " +
                "Используется исходный каталог ffmpeg.");

            // При неудаче передаём настоящий каталог, иначе yt-dlp упадёт
            // на этапе объединения дорожек с несуществующим путём.
            return fallback;
        }
    }

    /// <summary>
    /// Создаёт жёсткую ссылку на исполняемый файл, при неудаче копирует его.
    /// </summary>
    private void LinkOrCopy(string shimFolder, string fileName, string sourcePath)
    {
        string targetPath = Path.Combine(shimFolder, fileName);

        if (File.Exists(targetPath))
        {
            FileInfo targetInfo = new(targetPath);
            FileInfo sourceInfo = new(sourcePath);

            // Сравниваются длина и время изменения: замена ffmpeg на файл
            // той же длины иначе осталась бы незамеченной.
            bool isSameFile = targetInfo.Length == sourceInfo.Length
                              && Math.Abs((targetInfo.LastWriteTimeUtc - sourceInfo.LastWriteTimeUtc).TotalSeconds) < 2;

            if (isSameFile)
            {
                return;
            }

            TryDelete(targetPath);
        }

        try
        {
            File.CreateSymbolicLink(targetPath, sourcePath);
        }
        catch (Exception ex)
        {
            _logger.LogDebug(
                ex,
                "Не удалось создать жёсткую ссылку {Target} -> {Source}. Выполняется копирование файла.",
                targetPath,
                sourcePath);
            File.Copy(sourcePath, targetPath, overwrite: true);
        }
    }

    /// <summary>
    /// Удаляет файл, игнорируя занятый файл (вторая параллельная загрузка).
    /// </summary>
    private void TryDelete(string path)
    {
        try
        {
            File.Delete(path);
        }
        catch (IOException ex)
        {
            _logger.LogDebug(ex, "Файл занят другим процессом и не удалён: {Path}", path);
        }
        catch (UnauthorizedAccessException ex)
        {
            _logger.LogWarning(ex, "Нет прав на удаление файла: {Path}", path);
        }
    }

    /// <summary>
    /// Проверяет, что адрес является корректным HTTP(S)-адресом.
    /// </summary>
    /// <exception cref="ArgumentException">Если адрес пуст или имеет недопустимую схему.</exception>
    private static void ValidateUrl(string url)
    {
        if (string.IsNullOrWhiteSpace(url))
        {
            throw new ArgumentException("Укажите ссылку на видео.", nameof(url));
        }

        if (!Uri.TryCreate(url.Trim(), UriKind.Absolute, out Uri? uri)
            || (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps))
        {
            throw new ArgumentException(
                "Ссылка должна начинаться с http:// или https://",
                nameof(url));
        }
    }

    /// <summary>
    /// Добавляет дополнительные опции к списку аргументов.
    /// </summary>
    private static void AppendExtraFlags(List<string> args, string? extraFlags)
    {
        if (string.IsNullOrWhiteSpace(extraFlags))
        {
            return;
        }

        foreach (string flag in SplitArguments(extraFlags))
        {
            args.Add(flag);
        }
    }

    /// <summary>
    /// Разбивает строку аргументов на отдельные элементы, учитывая двойные кавычки.
    /// </summary>
    private static IEnumerable<string> SplitArguments(string input)
    {
        var current = new System.Text.StringBuilder();
        bool insideQuotes = false;
        bool hasContent = false;

        foreach (char c in input)
        {
            if (c == '"')
            {
                insideQuotes = !insideQuotes;
                hasContent = true;
                continue;
            }

            if (char.IsWhiteSpace(c) && !insideQuotes)
            {
                if (hasContent)
                {
                    yield return current.ToString();
                    current.Clear();
                    hasContent = false;
                }

                continue;
            }

            current.Append(c);
            hasContent = true;
        }

        if (hasContent)
        {
            yield return current.ToString();
        }
    }

    /// <summary>
    /// Проверяет, что формат аудио входит в список поддерживаемых.
    /// </summary>
    private static bool IsValidAudioFormat(string format)
        => AllowedAudioFormats.Contains(format.Trim());

    /// <summary>
    /// Отделяет содержательную часть вывода yt-dlp от служебных строк.
    /// </summary>
    private static string ExtractMeaningfulError(string standardError)
    {
        if (string.IsNullOrWhiteSpace(standardError))
        {
            return "yt-dlp не вернул описание ошибки.";
        }

        string[] lines = standardError
            .Split('\n', StringSplitOptions.RemoveEmptyEntries)
            .Select(line => line.Trim())
            .Where(line =>
                !line.StartsWith("[download]", StringComparison.Ordinal)
                && !line.StartsWith("[debug]", StringComparison.Ordinal)
                && !line.StartsWith("[info]", StringComparison.Ordinal))
            .ToArray();

        return lines.Length > 0
            ? string.Join(Environment.NewLine, lines.Reverse().Take(15))
            : standardError;
    }

    /// <inheritdoc />
    public async Task DownloadAsync(
        string url,
        string outputDirectory,
        string formatSelector,
        string? audioConvertFormat,
        IProgress<DownloadProgress> progress,
        CancellationToken cancellationToken,
        string? extraFlags = null)
    {
        _logger.LogInformation(
            "Начало загрузки. URL: {Url}, Директория: {Dir}, Формат: {Format}",
            url,
            outputDirectory,
            formatSelector);

        string ytdlpPath = _binaryLocator.GetYtdlpPath();

        // Определяем пути к ffmpeg и deno
        string ffmpegExe = _binaryLocator.GetFfmpegPath();
        string ffprobeExe = _binaryLocator.GetFfprobePath();
        string ffmpegDir = Path.GetDirectoryName(ffmpegExe) ?? string.Empty;
        string denoDir = Path.GetDirectoryName(_binaryLocator.GetDenoPath()) ?? string.Empty;

        string shimFolder = PrepareFfmpegShimFolder(ffmpegDir, ffmpegExe, ffprobeExe);

        if (!Directory.Exists(outputDirectory))
        {
            Directory.CreateDirectory(outputDirectory);
        }

        List<string> args = BuildDownloadArguments(
            url,
            outputDirectory,
            formatSelector,
            audioConvertFormat,
            shimFolder,
            extraFlags);

        // Добавляем директории deno и yt-dlp-shim в PATH, чтобы yt-dlp автоматически их нашёл
        string currentPath = Environment.GetEnvironmentVariable("PATH") ?? string.Empty;
        Dictionary<string, string> envVars = new()
        {
            { "PATH", $"{shimFolder}{Path.PathSeparator}{denoDir}{Path.PathSeparator}{currentPath}" }
        };

        ProcessRunResult result = await _processRunner.RunAsync(
            executablePath: ytdlpPath,
            arguments: args,
            cancellationToken: cancellationToken,
            onOutputReceived: line => ParseAndReport(line, progress),
            environmentVariables: envVars).ConfigureAwait(false);

        if (!result.IsSuccess)
        {
            _logger.LogError(
                "Загрузка завершилась с ошибкой. URL: {Url}, Код: {Code}", url, result.ExitCode);

            throw new InvalidOperationException(
                OutputPathHelper.Truncate(ExtractMeaningfulError(result.StandardError), MaxErrorTextLength));
        }

        _logger.LogInformation("Загрузка успешно завершена. URL: {Url}", url);
    }

    /// <summary>
    /// Формирует аргументы загрузки для yt-dlp.
    /// </summary>
    private static List<string> BuildDownloadArguments(
        string url,
        string outputDirectory,
        string formatSelector,
        string? audioConvertFormat,
        string shimFolder,
        string? extraFlags)
    {
        // Идентификатор ролика включается в имя: два видео с одинаковым
        // заголовком не конфликтуют между собой.
        string outputTemplate = Path.Combine(outputDirectory, "%(title).150B [%(id)s].%(ext)s");

        var args = new List<string>
        {
            "-f", formatSelector,
            "--ffmpeg-location", shimFolder,
            "-o", outputTemplate,
            "--no-playlist",
            "--no-warnings",
            "--retries", "10",
            "--fragment-retries", "10",
            "--socket-timeout", "30",
            "--extractor-args", "youtube:player-client=web,default",
            "--windows-filenames"
        };

        if (!string.IsNullOrEmpty(audioConvertFormat) && IsValidAudioFormat(audioConvertFormat))
        {
            args.Add("-x");
            args.Add("--audio-format");
            args.Add(audioConvertFormat);
        }

        AppendExtraFlags(args, extraFlags);

        // Разделитель -- не добавляется: после него все последующие аргументы
        // трактуются именами файлов. Адрес и так проходит проверку схемы
        // и не может начинаться с дефиса.
        args.Add(url);

        return args;
    }

    /// <inheritdoc />
    public async Task<VideoMetadata> GetVideoInfoAsync(
        string url,
        CancellationToken cancellationToken,
        string? extraFlags = null)
    {
        _logger.LogInformation("Анализ видео. URL: {Url}", url);

        string ytdlpPath = _binaryLocator.GetYtdlpPath();
        string denoDir = Path.GetDirectoryName(_binaryLocator.GetDenoPath()) ?? string.Empty;

        var args = new List<string>
        {
            "--dump-json",
            "--no-warnings",
            "--no-playlist",
            "--extractor-args", "youtube:player-client=web,default"
        };

        AppendExtraFlags(args, extraFlags);

        args.Add(url);

        string currentPath = Environment.GetEnvironmentVariable("PATH") ?? string.Empty;
        Dictionary<string, string> envVars = new()
        {
            { "PATH", $"{denoDir}{Path.PathSeparator}{currentPath}" }
        };

        ProcessRunResult result = await _processRunner.RunAsync(
            executablePath: ytdlpPath,
            arguments: args,
            cancellationToken: cancellationToken,
            environmentVariables: envVars).ConfigureAwait(false);

        if (!result.IsSuccess || string.IsNullOrWhiteSpace(result.StandardOutput))
        {
            throw new InvalidOperationException(
                "Не удалось получить сведения о видео. " +
OutputPathHelper.Truncate(ExtractMeaningfulError(result.StandardError), MaxErrorTextLength));
        }

        try
        {
            VideoMetadata metadata = ParseMetadata(result.StandardOutput);

            _logger.LogInformation(
                "Анализ завершён. Найдено форматов: {Count}, субтитров: {SubCount}",
                metadata.Formats.Count,
                metadata.Subtitles.Count);

            return await EnrichFromManifestAsync(url, metadata, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception ex)
        {
            _logger.LogError(ex, "Ошибка разбора JSON от yt-dlp.");
            throw;
        }
    }

    /// <summary>
    /// Разбирает JSON-вывод yt-dlp в модель метаданных ролика.
    /// </summary>
    private VideoMetadata ParseMetadata(string standardOutput)
    {
        // yt-dlp может вернуть несколько JSON (например, для плейлиста).
        // Берётся первая непустая строка.
        string json = standardOutput.Split(
            ['\r', '\n'],
            StringSplitOptions.RemoveEmptyEntries)[0];

        using JsonDocument doc = JsonDocument.Parse(json);
        JsonElement root = doc.RootElement;

        var formats = new List<VideoFormat>();

        if (root.TryGetProperty("formats", out JsonElement formatsArray))
        {
            foreach (JsonElement format in formatsArray.EnumerateArray())
            {
                AddFormat(formats, format);
            }
        }

        var subtitles = new List<SubtitleFormat>();

        ReadSubtitleGroup(root, "subtitles", isAutomatic: false, subtitles);
        ReadSubtitleGroup(root, "automatic_captions", isAutomatic: true, subtitles);

        return new VideoMetadata(
            ReadString(root, "id"),
            ReadString(root, "title", "Unknown"),
            ReadString(root, "uploader", "Unknown"),
            ReadRawText(root, "view_count", "0"),
            FormatDuration(root),
            ReadString(root, "thumbnail"),
            formats,
            subtitles);
    }

    /// <summary>
    /// Добавляет формат в список и его альтернативу для кодеков,
    /// которые нельзя объединить в MP4.
    /// </summary>
    private static void AddFormat(List<VideoFormat> formats, JsonElement format)
    {
        string vcodec = ReadString(format, "vcodec", "none");
        string acodec = ReadString(format, "acodec", "none");
        string ext = ReadString(format, "ext");
        string fileSize = ReadFileSize(format);

        var descriptor = new FormatDescriptor(
            ReadString(format, "format_id"),
            ext,
            ReadResolution(format),
            fileSize,
            vcodec,
            acodec,
            ReadFps(format),
            ReadString(format, "format_note"),
            acodec == "none" ? "Will merge audio" : "Built-in audio",
            ReadDynamicRange(format),
            ReadBitrate(format),
            ReadString(format, "language"));

        formats.Add(descriptor.ToVideoFormat(ext));

        // Видеопотоки AV1 и VP9 объединяются с аудио только в контейнере WebM.
        bool requiresWebm = vcodec != "none"
            && (vcodec.Contains("av01", StringComparison.OrdinalIgnoreCase)
                || vcodec.Contains("vp9", StringComparison.OrdinalIgnoreCase))
            && !ext.Equals("webm", StringComparison.OrdinalIgnoreCase);

        if (requiresWebm)
        {
            formats.Add(descriptor.ToVideoFormat("webm"));
        }
    }

    /// <summary>
    /// Читает группу субтитров из отчёта и дополняет коллекцию.
    /// </summary>
    private static void ReadSubtitleGroup(
        JsonElement root,
        string groupName,
        bool isAutomatic,
        List<SubtitleFormat> subtitles)
    {
        if (!root.TryGetProperty(groupName, out JsonElement group)
            || group.ValueKind != JsonValueKind.Object)
        {
            return;
        }

        foreach (JsonProperty language in group.EnumerateObject())
        {
            if (language.Value.ValueKind != JsonValueKind.Array)
            {
                continue;
            }

            foreach (JsonElement format in language.Value.EnumerateArray())
            {
                subtitles.Add(new SubtitleFormat(
                    language.Name,
                    ReadString(format, "name", language.Name),
                    ReadString(format, "ext", "vtt"),
                    isAutomatic));
            }
        }
    }

    /// <summary>
    /// Читает строковое свойство объекта JSON.
    /// </summary>
    private static string ReadString(JsonElement element, string propertyName, string defaultValue = "")
    {
        return element.TryGetProperty(propertyName, out JsonElement value)
            && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? defaultValue
            : defaultValue;
    }

    /// <summary>
    /// Читает свойство как есть, без преобразования типа.
    /// </summary>
    private static string ReadRawText(JsonElement element, string propertyName, string defaultValue)
    {
        return element.TryGetProperty(propertyName, out JsonElement value)
            ? value.GetRawText()
            : defaultValue;
    }

    /// <summary>
    /// Формирует текстовое представление длительности ролика.
    /// </summary>
    private static string FormatDuration(JsonElement root)
    {
        if (!root.TryGetProperty("duration", out JsonElement duration)
            || !duration.TryGetDouble(out double seconds))
        {
            return "Unknown";
        }

        TimeSpan span = TimeSpan.FromSeconds(seconds);

        return span.Hours > 0 ? span.ToString(@"h\:mm\:ss") : span.ToString(@"m\:ss");
    }

    /// <summary>
    /// Формирует разрешение формата по размерам кадра.
    /// </summary>
    private static string ReadResolution(JsonElement format)
    {
        if (format.TryGetProperty("width", out JsonElement width)
            && width.TryGetInt32(out int widthValue)
            && format.TryGetProperty("height", out JsonElement height)
            && height.TryGetInt32(out int heightValue)
            && widthValue > 0
            && heightValue > 0)
        {
            return $"{widthValue}x{heightValue}";
        }

        return "audio only";
    }

    /// <summary>
    /// Формирует текстовое представление частоты кадров.
    /// </summary>
    private static string ReadFps(JsonElement format)
    {
        return format.TryGetProperty("fps", out JsonElement fps)
            && fps.TryGetDouble(out double value)
            && value > 0
                ? $"{value}fps"
                : string.Empty;
    }

    /// <summary>
    /// Определяет размер файла формата с точностью или приблизительно.
    /// </summary>
    private static string ReadFileSize(JsonElement format)
    {
        if (format.TryGetProperty("filesize", out JsonElement size)
            && size.TryGetInt64(out long exact)
            && exact > 0)
        {
            return FormatMegabytes(exact);
        }

        if (format.TryGetProperty("filesize_approx", out JsonElement approx)
            && approx.TryGetInt64(out long approximate)
            && approximate > 0)
        {
            return "~" + FormatMegabytes(approximate);
        }

        return "Unknown";
    }

    /// <summary>
    /// Приводит размер в байтах к мегабайтам.
    /// </summary>
    private static string FormatMegabytes(long bytes)
    {
        return $"{bytes / 1024.0 / 1024.0:F2} MB";
    }

    /// <summary>
    /// Определяет динамический диапазон формата.
    /// </summary>
    private static string ReadDynamicRange(JsonElement format)
    {
        string range = ReadString(format, "dynamic_range", "SDR");

        return range.Contains("HDR", StringComparison.OrdinalIgnoreCase) ? "HDR" : "SDR";
    }

    /// <summary>
    /// Определяет битрейт формата по первому доступному значению.
    /// </summary>
    private static string ReadBitrate(JsonElement format)
    {
        foreach (string propertyName in new[] { "tbr", "vbr", "abr" })
        {
            if (format.TryGetProperty(propertyName, out JsonElement value)
                && value.TryGetDouble(out double bitrate))
            {
                return $"~{bitrate:F0} kbps";
            }
        }

        return string.Empty;
    }

    /// <summary>
    /// Дополняет сведения о ролике данными манифеста потоковой передачи,
    /// если адрес указывает на такой манифест.
    /// </summary>
    private async Task<VideoMetadata> EnrichFromManifestAsync(
        string url,
        VideoMetadata metadata,
        CancellationToken cancellationToken)
    {
        if (url.Contains(".mpd", StringComparison.OrdinalIgnoreCase))
        {
            return await TryEnrichFromMpdAsync(url, metadata, cancellationToken).ConfigureAwait(false);
        }

        if (url.Contains(".m3u8", StringComparison.OrdinalIgnoreCase))
        {
            return await TryEnrichFromM3u8Async(url, metadata, cancellationToken).ConfigureAwait(false);
        }

        bool isManifest = url.Contains(".manifest", StringComparison.OrdinalIgnoreCase)
            || url.Contains(".ism", StringComparison.OrdinalIgnoreCase);

        return isManifest
            ? await TryEnrichFromManifestAsync(url, metadata, cancellationToken).ConfigureAwait(false)
            : metadata;
    }

    /// <summary>
    /// Общие сведения о формате, используемые при построении модели
    /// и её альтернативы в другом контейнере.
    /// </summary>
    private sealed record FormatDescriptor(
        string Id,
        string Extension,
        string Resolution,
        string FileSize,
        string VideoCodec,
        string AudioCodec,
        string Fps,
        string Note,
        string AudioStatus,
        string DynamicRange,
        string Bitrate,
        string Language)
    {
        /// <summary>
        /// Создаёт описание формата с указанным расширением.
        /// </summary>
        public VideoFormat ToVideoFormat(string extension)
        {
            return new VideoFormat(
                Id,
                extension,
                Resolution,
                FileSize,
                VideoCodec,
                AudioCodec,
                Fps,
                Note,
                AudioStatus,
                DynamicRange,
                Bitrate,
Language);
        }
    }

    /// <summary>
    /// Парсит строку вывода yt-dlp и публикует обновление прогресса.
    /// </summary>
    private static void ParseAndReport(string line, IProgress<DownloadProgress> progress)
    {
        // Пробуем полное совпадение (процент + скорость + ETA)
        Match full = ProgressRegex.Match(line);
        if (full.Success)
        {
            double.TryParse(
                full.Groups["percent"].Value,
                System.Globalization.NumberStyles.Float,
                System.Globalization.CultureInfo.InvariantCulture,
                out double percent);

            progress.Report(new DownloadProgress
            {
                Percent = percent,
                Speed = full.Groups["speed"].Value,
                Eta = full.Groups["eta"].Value,
                TotalSize = full.Groups["size"].Value,
                StatusLine = line.Trim()
            });
            return;
        }

        // Пробуем только процент (например, на финале "100%")
        Match percentOnly = PercentOnlyRegex.Match(line);
        if (percentOnly.Success)
        {
            double.TryParse(
                percentOnly.Groups["percent"].Value,
                System.Globalization.NumberStyles.Float,
                System.Globalization.CultureInfo.InvariantCulture,
                out double percent);

            progress.Report(new DownloadProgress
            {
                Percent = percent,
                Speed = string.Empty,
                Eta = "--",
                StatusLine = line.Trim()
            });
        }
    }

    /// <summary>
    /// Асинхронно загружает и парсит XML-манифест MPD для извлечения точной длительности,
    /// FPS и приблизительного размера файлов.
    /// </summary>
    /// <param name="url">URL-адрес манифеста MPD.</param>
    /// <param name="metadata">Исходные метаданные, полученные от yt-dlp.</param>
    /// <param name="cancellationToken">Токен отмены.</param>
    /// <returns>Обогащенный объект VideoMetadata с валидными значениями.</returns>
    private async Task<VideoMetadata> TryEnrichFromMpdAsync(
        string url,
        VideoMetadata metadata,
        CancellationToken cancellationToken)
    {
        try
        {
            _logger.LogInformation("Начало обогащения метаданных из MPD-манифеста по адресу: {Url}", url);

            string xmlContent = await _httpClient.GetStringAsync(url, cancellationToken);
            if (string.IsNullOrWhiteSpace(xmlContent))
            {
                return metadata;
            }

            XDocument doc = XDocument.Parse(xmlContent);
            XNamespace ns = doc.Root?.Name.Namespace ?? "urn:mpeg:dash:schema:mpd:2011";

            // 1. Парсинг длительности медиа
            double durationSeconds = 0;
            string durationStr = metadata.Duration;
            string? durationAttr = doc.Root?.Attribute("mediaPresentationDuration")?.Value;
            if (!string.IsNullOrEmpty(durationAttr))
            {
                try
                {
                    TimeSpan ts = System.Xml.XmlConvert.ToTimeSpan(durationAttr);
                    durationSeconds = ts.TotalSeconds;
                    durationStr = ts.Hours > 0 ? ts.ToString(@"h\:mm\:ss") : ts.ToString(@"m\:ss");
                    _logger.LogInformation("Извлечена длительность из XML MPD: {Duration} ({Seconds} сек.)", durationStr, durationSeconds);
                }
                catch (Exception ex)
                {
                    _logger.LogWarning(ex, "Ошибка при парсинге mediaPresentationDuration: {Val}", durationAttr);
                }
            }

            // 2. Сбор данных об AdaptationSet (Label, Language) и Representation (FPS, bandwidth)
            IEnumerable<XElement> adaptationSets = doc.Descendants(ns + "AdaptationSet");
            var repData = new Dictionary<string, (string fps, double bandwidth, string label, string lang)>(StringComparer.OrdinalIgnoreCase);

            foreach (XElement set in adaptationSets)
            {
                string setLang = set.Attribute("lang")?.Value ?? "";
                string setLabel = set.Element(ns + "Label")?.Value?.Trim() ?? "";

                if (string.IsNullOrEmpty(setLabel))
                {
                    setLabel = set.Elements().FirstOrDefault(e => e.Name.LocalName.Equals("Label", StringComparison.OrdinalIgnoreCase))?.Value?.Trim() ?? "";
                }

                if (string.IsNullOrEmpty(setLabel))
                {
                    XElement? role = set.Elements().FirstOrDefault(e => e.Name.LocalName.Equals("Role", StringComparison.OrdinalIgnoreCase));
                    if (role != null)
                    {
                        string roleVal = role.Attribute("value")?.Value ?? "";
                        if (!string.IsNullOrEmpty(roleVal) && roleVal != "main" && roleVal != "alternate")
                        {
                            setLabel = roleVal;
                        }
                    }
                }

                IEnumerable<XElement> representations = set.Descendants(ns + "Representation");
                foreach (XElement rep in representations)
                {
                    string id = rep.Attribute("id")?.Value ?? "";
                    if (string.IsNullOrEmpty(id)) continue;

                    string fpsStr = "";
                    string? frameRateAttr = rep.Attribute("frameRate")?.Value;
                    if (!string.IsNullOrEmpty(frameRateAttr))
                    {
                        if (frameRateAttr.Contains('/'))
                        {
                            string[] parts = frameRateAttr.Split('/');
                            if (parts.Length == 2 && double.TryParse(parts[0], out double num) && double.TryParse(parts[1], out double den) && den > 0)
                            {
                                fpsStr = $"{Math.Round(num / den, 2)}fps";
                            }
                        }
                        else if (double.TryParse(frameRateAttr, out double fpsVal))
                        {
                            fpsStr = $"{fpsVal}fps";
                        }
                    }

                    double bandwidth = 0;
                    string? bandwidthAttr = rep.Attribute("bandwidth")?.Value;
                    if (!string.IsNullOrEmpty(bandwidthAttr))
                    {
                        double.TryParse(bandwidthAttr, out bandwidth);
                    }

                    repData[id] = (fpsStr, bandwidth, setLabel, setLang);
                }
            }

            // 3. Обновление индивидуальных форматов
            var enrichedFormats = new List<VideoFormat>();
            foreach (VideoFormat format in metadata.Formats)
            {
                string fps = format.Fps;
                string fileSize = format.FileSize;
                string note = format.Note;
                string lang = format.Language;

                if (repData.TryGetValue(format.FormatId, out (string fps, double bandwidth, string label, string lang) data))
                {
                    if (string.IsNullOrEmpty(fps) && !string.IsNullOrEmpty(data.fps))
                    {
                        fps = data.fps;
                    }

                    if (!string.IsNullOrWhiteSpace(data.label))
                    {
                        note = data.label;
                    }

                    if (!string.IsNullOrWhiteSpace(data.lang))
                    {
                        lang = data.lang;
                    }

                    // Если размер не указан, рассчитываем на основе битрейта (bandwidth) и длительности
                    if ((string.IsNullOrEmpty(fileSize) || fileSize == "Unknown") && durationSeconds > 0)
                    {
                        double bitrateBps = data.bandwidth > 0 ? data.bandwidth : 0;
                        if (bitrateBps == 0)
                        {
                            Match matchBitrate = Regex.Match(format.Bitrate, @"(\d+)");
                            if (matchBitrate.Success && double.TryParse(matchBitrate.Groups[1].Value, out double kbps))
                            {
                                bitrateBps = kbps * 1000;
                            }
                        }

                        if (bitrateBps > 0)
                        {
                            double bytes = (bitrateBps / 8.0) * durationSeconds;
                            double mb = bytes / (1024.0 * 1024.0);
                            fileSize = $"~{mb:F2} MB";
                        }
                    }
                }

                enrichedFormats.Add(new VideoFormat(
                    format.FormatId,
                    format.Extension,
                    format.Resolution,
                    fileSize,
                    format.VideoCodec,
                    format.AudioCodec,
                    fps,
                    note,
                    format.AudioStatus,
                    format.Hdr,
                    format.Bitrate,
                    lang));
            }

            // 4. Обогащение общих полей превью
            string title = metadata.Title;
            if (title == "manifest" || string.IsNullOrWhiteSpace(title))
            {
                title = "DASH Видеопоток";
            }

            string channel = metadata.Channel;
            if ((channel == "Unknown" || string.IsNullOrWhiteSpace(channel)) && Uri.TryCreate(url, UriKind.Absolute, out Uri? parsedUri))
            {
                channel = parsedUri.Host;
            }

            _logger.LogInformation("Метаданные MPD успешно обогащены. Длительность: {Duration}, Канал: {Channel}", durationStr, channel);

            return new VideoMetadata(
                metadata.Id,
                title,
                channel,
                metadata.ViewCount,
                durationStr,
                metadata.ThumbnailUrl,
                enrichedFormats,
                metadata.Subtitles);
        }
        catch (Exception ex)
        {
            _logger.LogWarning(ex, "Ошибка при парсинге и обогащении метаданных из MPD. Использованы исходные данные.");
            return metadata;
        }
    }
    /// <summary>
    /// Асинхронно загружает и парсит HLS-плейлист (.m3u8) для извлечения длительности,
    /// и битрейта для подсчета примерного размера файлов.
    /// </summary>
    /// <param name="url">URL-адрес плейлиста HLS.</param>
    /// <param name="metadata">Исходные метаданные, полученные от yt-dlp.</param>
    /// <param name="cancellationToken">Токен отмены.</param>
    /// <returns>Обогащенный объект VideoMetadata с валидными значениями.</returns>
    private async Task<VideoMetadata> TryEnrichFromM3u8Async(
        string url,
        VideoMetadata metadata,
        CancellationToken cancellationToken)
    {
        try
        {
            _logger.LogInformation("Начало обогащения метаданных из M3U8-плейлиста по адресу: {Url}", url);

            string m3u8Content = await _httpClient.GetStringAsync(url, cancellationToken);
            if (string.IsNullOrWhiteSpace(m3u8Content))
            {
                return metadata;
            }

            // 1. Поиск длительности (#EXTINF:10.0)
            double durationSeconds = 0;
            string durationStr = metadata.Duration;
            MatchCollection extinfMatches = Regex.Matches(m3u8Content, @"#EXTINF:([\d.]+)");
            if (extinfMatches.Count > 0)
            {
                foreach (Match match in extinfMatches)
                {
                    if (double.TryParse(match.Groups[1].Value, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out double val))
                    {
                        durationSeconds += val;
                    }
                }
                TimeSpan ts = TimeSpan.FromSeconds(durationSeconds);
                durationStr = ts.Hours > 0 ? ts.ToString(@"h\:mm\:ss") : ts.ToString(@"m\:ss");
                _logger.LogInformation("Успешно извлечена общая длительность из плейлиста M3U8: {Duration} ({Seconds} сек.)", durationStr, durationSeconds);
            }

            // 2. Обновление индивидуальных форматов
            var enrichedFormats = new List<VideoFormat>();
            foreach (VideoFormat format in metadata.Formats)
            {
                string fileSize = format.FileSize;
                
                // Если размер не указан, рассчитываем на основе битрейта
                if ((string.IsNullOrEmpty(fileSize) || fileSize == "Unknown") && durationSeconds > 0)
                {
                    double bitrateBps = 0;
                    Match matchBitrate = Regex.Match(format.Bitrate, @"(\d+)");
                    if (matchBitrate.Success && double.TryParse(matchBitrate.Groups[1].Value, out double kbps))
                    {
                        bitrateBps = kbps * 1000;
                    }
                    else if (format.FormatId.All(char.IsDigit) && double.TryParse(format.FormatId, out double fmtIdBps))
                    {
                        bitrateBps = fmtIdBps; // Иногда yt-dlp использует битрейт в качестве ID формата
                    }

                    if (bitrateBps > 0)
                    {
                        double bytes = (bitrateBps / 8.0) * durationSeconds;
                        double mb = bytes / (1024.0 * 1024.0);
                        fileSize = $"~{mb:F2} MB";
                    }
                }

                enrichedFormats.Add(new VideoFormat(
                    format.FormatId,
                    format.Extension,
                    format.Resolution,
                    fileSize,
                    format.VideoCodec,
                    format.AudioCodec,
                    format.Fps,
                    format.Note,
                    format.AudioStatus,
                    format.Hdr,
                    format.Bitrate,
                    format.Language));
            }

            // 3. Обогащение общих полей заголовка
            string title = metadata.Title;
            if (title.Contains("manifest", StringComparison.OrdinalIgnoreCase) || title.Contains("playlist", StringComparison.OrdinalIgnoreCase) || string.IsNullOrWhiteSpace(title))
            {
                title = "HLS Видеопоток";
            }

            string channel = metadata.Channel;
            if ((channel == "Unknown" || string.IsNullOrWhiteSpace(channel)) && Uri.TryCreate(url, UriKind.Absolute, out Uri? parsedUri))
            {
                channel = parsedUri.Host;
            }

            _logger.LogInformation("Метаданные M3U8 успешно обогащены и сформированы для возврата в вызывающий код.");

            return new VideoMetadata(
                metadata.Id, title, channel, metadata.ViewCount,
                durationStr, metadata.ThumbnailUrl, enrichedFormats, metadata.Subtitles);
        }
        catch (Exception ex)
        {
            _logger.LogError(ex, "Критическая ошибка при попытке парсинга и обогащения метаданных из M3U8 плейлиста. Возвращены исходные данные. URL: {Url}", url);
            return metadata;
        }
    }

    /// <summary>
    /// Асинхронно загружает и парсит Smooth Streaming манифест (.ism/Manifest) для извлечения длительности,
    /// и битрейта для подсчета примерного размера файлов.
    /// </summary>
    /// <param name="url">URL-адрес манифеста Smooth Streaming.</param>
    /// <param name="metadata">Исходные метаданные, полученные от yt-dlp.</param>
    /// <param name="cancellationToken">Токен отмены.</param>
    /// <returns>Обогащенный объект VideoMetadata с валидными значениями.</returns>
    private async Task<VideoMetadata> TryEnrichFromManifestAsync(
        string url,
        VideoMetadata metadata,
        CancellationToken cancellationToken)
    {
        try
        {
            _logger.LogInformation("Начало обогащения метаданных из Smooth Streaming манифеста по адресу: {Url}", url);

            string xmlContent = await _httpClient.GetStringAsync(url, cancellationToken);
            if (string.IsNullOrWhiteSpace(xmlContent))
            {
                return metadata;
            }

            XDocument doc = XDocument.Parse(xmlContent);

            // 1. Поиск длительности
            double durationSeconds = 0;
            string durationStr = metadata.Duration;
            
            XElement? smoothMedia = doc.Descendants().FirstOrDefault(e => e.Name.LocalName == "SmoothStreamingMedia");
            if (smoothMedia != null)
            {
                string? durationAttr = smoothMedia.Attribute("Duration")?.Value;
                string timeScaleAttr = smoothMedia.Attribute("TimeScale")?.Value ?? "10000000"; // default 10M
                
                if (!string.IsNullOrEmpty(durationAttr) && double.TryParse(durationAttr, out double dVal) && double.TryParse(timeScaleAttr, out double tVal) && tVal > 0)
                {
                    durationSeconds = dVal / tVal;
                    TimeSpan ts = TimeSpan.FromSeconds(durationSeconds);
                    durationStr = ts.Hours > 0 ? ts.ToString(@"h\:mm\:ss") : ts.ToString(@"m\:ss");
                    _logger.LogInformation("Успешно извлечена длительность из манифеста Smooth Streaming: {Duration} ({Seconds} сек.)", durationStr, durationSeconds);
                }
            }

            // 2. Обновление индивидуальных форматов
            var enrichedFormats = new List<VideoFormat>();
            foreach (VideoFormat format in metadata.Formats)
            {
                string fileSize = format.FileSize;
                
                // Если размер не указан, рассчитываем на основе битрейта
                if ((string.IsNullOrEmpty(fileSize) || fileSize == "Unknown") && durationSeconds > 0)
                {
                    double bitrateBps = 0;
                    Match matchBitrate = Regex.Match(format.Bitrate, @"(\d+)");
                    if (matchBitrate.Success && double.TryParse(matchBitrate.Groups[1].Value, out double kbps))
                    {
                        bitrateBps = kbps * 1000;
                    }

                    if (bitrateBps > 0)
                    {
                        double bytes = (bitrateBps / 8.0) * durationSeconds;
                        double mb = bytes / (1024.0 * 1024.0);
                        fileSize = $"~{mb:F2} MB";
                    }
                }

                enrichedFormats.Add(new VideoFormat(
                    format.FormatId,
                    format.Extension,
                    format.Resolution,
                    fileSize,
                    format.VideoCodec,
                    format.AudioCodec,
                    format.Fps,
                    format.Note,
                    format.AudioStatus,
                    format.Hdr,
                    format.Bitrate,
                    format.Language));
            }

            // 3. Обогащение общих полей заголовка
            string title = metadata.Title;
            if (title.Contains("manifest", StringComparison.OrdinalIgnoreCase) || title.Contains("playlist", StringComparison.OrdinalIgnoreCase) || string.IsNullOrWhiteSpace(title))
            {
                title = "Smooth Streaming Видеопоток";
            }

            string channel = metadata.Channel;
            if ((channel == "Unknown" || string.IsNullOrWhiteSpace(channel)) && Uri.TryCreate(url, UriKind.Absolute, out Uri? parsedUri))
            {
                channel = parsedUri.Host;
            }

            _logger.LogInformation("Метаданные Smooth Streaming успешно обогащены и сформированы для возврата в вызывающий код.");

            return new VideoMetadata(
                metadata.Id, title, channel, metadata.ViewCount,
                durationStr, metadata.ThumbnailUrl, enrichedFormats, metadata.Subtitles);
        }
        catch (Exception ex)
        {
            _logger.LogError(ex, "Критическая ошибка при попытке парсинга и обогащения метаданных из Smooth Streaming манифеста. Возвращены исходные данные. URL: {Url}", url);
            return metadata;
        }
    }
}
