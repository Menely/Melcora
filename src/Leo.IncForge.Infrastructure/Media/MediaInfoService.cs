namespace Leo.IncForge.Infrastructure.Media;

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Models;

using Microsoft.Extensions.Logging;

/// <summary>
/// Сервис глубинного анализа параметров медиаконтейнера и медиапотоков через ffprobe.
/// </summary>
public sealed class MediaInfoService(
    IProcessRunner processRunner,
    IBinaryLocator binaryLocator,
    ILogger<MediaInfoService> logger) : IMediaInfoService
{
    /// <summary>
    /// Таймаут анализа файла.
    /// </summary>
    private static readonly TimeSpan AnalyzeTimeout = TimeSpan.FromMinutes(2);

    /// <summary>
    /// Единицы измерения размера файла.
    /// </summary>
    private static readonly string[] SizeUnits = ["Б", "КБ", "МБ", "ГБ", "ТБ", "ПБ"];

    private readonly IProcessRunner _processRunner = processRunner;
    private readonly IBinaryLocator _binaryLocator = binaryLocator;
    private readonly ILogger<MediaInfoService> _logger = logger;

    /// <inheritdoc />
    public async Task<MediaInfoDetails> AnalyzeAsync(
        string filePath,
        CancellationToken cancellationToken = default)
    {
        if (!File.Exists(filePath))
        {
            throw new FileNotFoundException("Файл для анализа не найден.", filePath);
        }

        _logger.LogInformation("Запуск детального анализа MediaInfo для файла: {Path}", filePath);

        string ffprobePath = _binaryLocator.GetFfprobePath();

        List<string> arguments =
        [
            "-v", "quiet",
            "-print_format", "json",
            "-show_format",
            "-show_streams",
            "-show_chapters",
            OutputPathHelper.EnsureRooted(filePath)
        ];

        ProcessRunResult result;
        try
        {
            result = await _processRunner.RunAsync(
                ffprobePath,
                arguments,
                cancellationToken,
                timeout: AnalyzeTimeout).ConfigureAwait(false);
        }
        catch (TimeoutException ex)
        {
            _logger.LogError(ex, "Превышено время анализа файла {Path}", filePath);
            throw new InvalidOperationException(ex.Message, ex);
        }

        if (!result.IsSuccess || string.IsNullOrWhiteSpace(result.StandardOutput))
        {
            throw new InvalidOperationException(
                $"Не удалось проанализировать файл средствами ffprobe. " +
                $"Код возврата: {result.ExitCode}.");
        }

        try
        {
            return ParseJsonReport(filePath, result.StandardOutput);
        }
        catch (JsonException ex)
        {
            _logger.LogError(ex, "Отчёт ffprobe для {Path} содержит некорректный JSON", filePath);

            throw new InvalidOperationException(
                "Отчёт ffprobe содержит некорректные данные и не может быть отображён.",
                ex);
        }
    }

    /// <summary>
    /// Разбирает JSON-отчёт ffprobe в модель отображения.
    /// </summary>
    private MediaInfoDetails ParseJsonReport(string filePath, string jsonOutput)
    {
        using JsonDocument doc = JsonDocument.Parse(jsonOutput);
        JsonElement root = doc.RootElement;

        FileInfo fileInfo = new(filePath);
        string fileSizeFormatted = FormatFileSize(fileInfo.Exists ? fileInfo.Length : 0);

        FormatSummary summary = ReadFormatSummary(root);

        var streams = new StreamCollections();

        if (root.TryGetProperty("streams", out JsonElement streamsElement)
            && streamsElement.ValueKind == JsonValueKind.Array)
        {
            foreach (JsonElement stream in streamsElement.EnumerateArray())
            {
                ReadStream(stream, streams);
            }
        }

        return new MediaInfoDetails
        {
            FilePath = filePath,
            FileName = fileInfo.Name,
            FileSizeFormatted = fileSizeFormatted,
            FormatName = summary.FormatName,
            DurationFormatted = summary.Duration,
            OverallBitrateFormatted = summary.Bitrate,
            VideoStreams = streams.Video,
            AudioStreams = streams.Audio,
            SubtitleStreams = streams.Subtitles,
            RawJsonReport = FormatPrettyJson(jsonOutput),
            FormattedTextReport = BuildTextReport(
                fileInfo.Name,
                fileSizeFormatted,
                summary.FormatName,
                summary.Duration,
                summary.Bitrate,
                streams.Video,
                streams.Audio,
                streams.Subtitles)
        };
    }

    /// <summary>
    /// Читает сведения о контейнере из раздела format отчёта.
    /// </summary>
    private static FormatSummary ReadFormatSummary(JsonElement root)
    {
        var summary = new FormatSummary();

        if (!root.TryGetProperty("format", out JsonElement format))
        {
            return summary;
        }

        summary.FormatName = JsonValueHelper.GetString(format, "format_long_name");

        if (string.IsNullOrEmpty(summary.FormatName))
        {
            summary.FormatName = JsonValueHelper.GetString(format, "format_name", "Неизвестно");
        }

        if (JsonValueHelper.GetDouble(format, "duration") is double durationSeconds and > 0)
        {
            TimeSpan span = TimeSpan.FromSeconds(durationSeconds);
            summary.Duration = span.Hours > 0 ? span.ToString(@"hh\:mm\:ss") : span.ToString(@"mm\:ss");
        }

        if (JsonValueHelper.GetDouble(format, "bit_rate") is double bitrate and > 0)
        {
            summary.Bitrate = $"{Math.Round(bitrate / 1000):0} кб/с";
        }

        return summary;
    }

    /// <summary>
    /// Определяет тип потока и добавляет его в соответствующую коллекцию.
    /// </summary>
    private static void ReadStream(JsonElement stream, StreamCollections streams)
    {
        string codecType = JsonValueHelper.GetString(stream, "codec_type");

        if (codecType.Equals("video", StringComparison.OrdinalIgnoreCase))
        {
            streams.Video.Add(ReadVideoStream(stream));
        }
        else if (codecType.Equals("audio", StringComparison.OrdinalIgnoreCase))
        {
            streams.Audio.Add(ReadAudioStream(stream));
        }
        else if (codecType.Equals("subtitle", StringComparison.OrdinalIgnoreCase))
        {
            int index = JsonValueHelper.GetInt32(stream, "index", -1);
            streams.Subtitles.Add(new MediaInfoSubtitleStream(
                index,
                JsonValueHelper.GetString(stream, "codec_name"),
                JsonValueHelper.GetTag(stream, "language"),
                JsonValueHelper.GetTag(stream, "title")));
        }
    }

    /// <summary>
    /// Формирует описание видеопотока.
    /// </summary>
    private static MediaInfoVideoStream ReadVideoStream(JsonElement stream)
    {
        int width = JsonValueHelper.GetInt32(stream, "width");
        int height = JsonValueHelper.GetInt32(stream, "height");

        string resolution = width > 0 && height > 0
            ? $"{width}x{height}"
            : "Неизвестно";

        return new MediaInfoVideoStream(
            JsonValueHelper.GetInt32(stream, "index", -1),
            JsonValueHelper.GetString(stream, "codec_name"),
            JsonValueHelper.GetString(stream, "codec_long_name"),
            resolution,
            JsonValueHelper.GetString(stream, "display_aspect_ratio", "—"),
            ParseFps(stream),
            FormatBitrate(JsonValueHelper.GetDouble(stream, "bit_rate")),
            JsonValueHelper.GetString(stream, "pix_fmt", "—"),
            JsonValueHelper.GetString(stream, "color_space", "—"),
            DetectDynamicRange(stream));
    }

    /// <summary>
    /// Формирует описание аудиопотока.
    /// </summary>
    private static MediaInfoAudioStream ReadAudioStream(JsonElement stream)
    {
        int sampleRate = JsonValueHelper.GetInt32(stream, "sample_rate");

        string sampleRateText = sampleRate > 0
            ? string.Format(CultureInfo.InvariantCulture, "{0} Гц", sampleRate)
            : "—";

        return new MediaInfoAudioStream(
            JsonValueHelper.GetInt32(stream, "index", -1),
            JsonValueHelper.GetString(stream, "codec_name"),
            JsonValueHelper.GetString(stream, "codec_long_name"),
            FormatChannels(JsonValueHelper.GetInt32(stream, "channels")),
            sampleRateText,
            FormatBitrate(JsonValueHelper.GetDouble(stream, "bit_rate")),
            JsonValueHelper.GetTag(stream, "language"),
            JsonValueHelper.GetTag(stream, "title"));
    }

    /// <summary>
    /// Определяет динамический диапазон видеопотока по полям цветового описания.
    /// </summary>
    private static string DetectDynamicRange(JsonElement stream)
    {
        string colorTransfer = JsonValueHelper.GetString(stream, "color_transfer");
        string colorPrimaries = JsonValueHelper.GetString(stream, "color_primaries");

        if (colorTransfer.Contains("smpte2084", StringComparison.OrdinalIgnoreCase)
            || colorPrimaries.Contains("bt2020", StringComparison.OrdinalIgnoreCase))
        {
            return "HDR10";
        }

        if (colorTransfer.Contains("arib-std-b67", StringComparison.OrdinalIgnoreCase))
        {
            return "HLG";
        }

        return "SDR";
    }

    /// <summary>
    /// Разбирает частоту кадров из дробного представления вида «25/1».
    /// </summary>
    private static string ParseFps(JsonElement stream)
    {
        string rate = JsonValueHelper.GetString(stream, "r_frame_rate");

        if (!rate.Contains('/'))
        {
            return "Неизвестно";
        }

        string[] parts = rate.Split('/');

        if (parts.Length == 2
            && double.TryParse(parts[0], NumberStyles.Float, CultureInfo.InvariantCulture, out double num)
            && double.TryParse(parts[1], NumberStyles.Float, CultureInfo.InvariantCulture, out double den)
            && den > 0)
        {
            return string.Format(CultureInfo.InvariantCulture, "{0:0.##} FPS", num / den);
        }

        return "Неизвестно";
    }

    /// <summary>
    /// Форматирует битрейт в килобитах в секунду.
    /// </summary>
    private static string FormatBitrate(double bitsPerSecond)
        => bitsPerSecond > 0
            ? string.Format(CultureInfo.InvariantCulture, "{0:0} кб/с", bitsPerSecond / 1000)
            : "Неизвестно";

    /// <summary>
    /// Возвращает человекочитаемое описание количества аудиоканалов.
    /// </summary>
    private static string FormatChannels(int channels) => channels switch
    {
        1 => "1.0 (Моно)",
        2 => "2.0 (Стерео)",
        6 => "5.1 (Объёмный)",
        8 => "7.1 (Объёмный)",
        0 => "—",
        _ => string.Format(CultureInfo.InvariantCulture, "{0} каналов", channels)
    };

    /// <summary>
    /// Форматирует размер файла в человекочитаемом виде.
    /// </summary>
    private static string FormatFileSize(long bytes)
    {
        if (bytes <= 0)
        {
            return "0 Б";
        }

        int group = (int)(Math.Log(bytes) / Math.Log(1024));
        group = Math.Clamp(group, 0, SizeUnits.Length - 1);

        return string.Format(
            CultureInfo.InvariantCulture,
            "{0:0.##} {1}",
            bytes / Math.Pow(1024, group),
            SizeUnits[group]);
    }

    /// <summary>
    /// Переформатирует JSON с отступами для отображения.
    /// </summary>
    private string FormatPrettyJson(string jsonString)
    {
        try
        {
            using JsonDocument doc = JsonDocument.Parse(jsonString);

            return JsonSerializer.Serialize(
                doc.RootElement,
                new JsonSerializerOptions { WriteIndented = true });
        }
        catch (JsonException ex)
        {
            // Отдаём исходный текст: разбор уже выполнен вызывающим кодом,
            // повторный сбой означает лишь отсутствие форматирования.
            _logger.LogWarning(ex, "Отчёт ffprobe не удалось переформатировать.");
            return jsonString;
        }
    }

    /// <summary>
    /// Формирует текстовый отчёт для пользователя.
    /// </summary>
    private static string BuildTextReport(
        string fileName,
        string fileSize,
        string format,
        string duration,
        string overallBitrate,
        List<MediaInfoVideoStream> videoStreams,
        List<MediaInfoAudioStream> audioStreams,
        List<MediaInfoSubtitleStream> subtitleStreams)
    {
        var sb = new StringBuilder();
        sb.AppendLine($"=== MediaInfo отчёт: {fileName} ===");
        sb.AppendLine($"Размер файла: {fileSize}");
        sb.AppendLine($"Контейнер: {format}");
        sb.AppendLine($"Длительность: {duration}");
        sb.AppendLine($"Общий битрейт: {overallBitrate}");
        sb.AppendLine();

        if (videoStreams.Count > 0)
        {
            sb.AppendLine("--- Видеопотоки ---");
            foreach (var v in videoStreams)
            {
                sb.AppendLine($"[#0:{v.Index}] {v.Codec.ToUpperInvariant()} ({v.CodecLongName}) | " +
                              $"Разрешение: {v.Resolution} | {v.Fps} | Битрейт: {v.BitrateFormatted} | " +
                              $"Цвет: {v.DynamicRange} ({v.PixelFormat})");
            }

            sb.AppendLine();
        }

        if (audioStreams.Count > 0)
        {
            sb.AppendLine("--- Аудиодорожки ---");
            foreach (var a in audioStreams)
            {
                sb.AppendLine($"[#0:{a.Index}] {a.Codec.ToUpperInvariant()} | " +
                              $"Каналы: {a.ChannelsFormatted} | Дискретизация: {a.SampleRateFormatted} | " +
                              $"Битрейт: {a.BitrateFormatted} | Язык: {a.Language} | {a.Title}");
            }

            sb.AppendLine();
        }

        if (subtitleStreams.Count > 0)
        {
            sb.AppendLine("--- Субтитры ---");
            foreach (var s in subtitleStreams)
            {
                sb.AppendLine($"[#0:{s.Index}] {s.Codec.ToUpperInvariant()} | Язык: {s.Language} | {s.Title}");
            }
        }

        return sb.ToString();
    }

    /// <summary>
    /// Сведения о контейнере из раздела format отчёта ffprobe.
    /// </summary>
    private sealed class FormatSummary
    {
        public string FormatName { get; set; } = "Неизвестно";

        public string Duration { get; set; } = "00:00:00";

        public string Bitrate { get; set; } = "Неизвестно";
    }

    /// <summary>
    /// Коллекции потоков по типам.
    /// </summary>
    private sealed class StreamCollections
    {
        public List<MediaInfoVideoStream> Video { get; } = [];

        public List<MediaInfoAudioStream> Audio { get; } = [];

        public List<MediaInfoSubtitleStream> Subtitles { get; } = [];
    }
}