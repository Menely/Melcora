namespace Leo.IncForge.Infrastructure.Audio;

using System;
using System.Collections.Generic;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Entities;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализует кодирование аудио через ffmpeg.
/// Поддерживаемые форматы: WAV, FLAC, OPUS, MP3, AC3, EAC3.
/// Прогресс определяется разбором строк вывода ffmpeg.
/// </summary>
public sealed class FfmpegEncoder(
    IBinaryLocator binaryLocator,
    IProcessRunner processRunner,
    ILogger<FfmpegEncoder> logger)
    : FfmpegEncoderBase(binaryLocator, processRunner, logger), IAudioEncoder
{
    private static readonly IReadOnlyList<string> _supportedFormats =
    [
        "WAV", "FLAC", "OPUS", "MP3", "AC3", "EAC3"
    ];

    /// <inheritdoc />
    public IReadOnlyList<string> SupportedFormats => _supportedFormats;

    /// <inheritdoc />
    public bool Supports(string format)
        => _supportedFormats.Contains(format, StringComparer.OrdinalIgnoreCase);

    /// <inheritdoc />
    protected override string ToolName => "FFmpeg";

    /// <inheritdoc />
    protected override string BuildOutputPath(ConversionJob job)
    {
        string extension = job.TargetFormat.ToLowerInvariant() switch
        {
            "wav" or "flac" or "opus" or "mp3" or "ac3" or "eac3"
                => "." + job.TargetFormat.ToLowerInvariant(),
            _ => ".audio"
        };

        return OutputPathHelper.BuildOutputPath(
            job.OutputDirectory,
            job.InputFilePath,
            extension,
            overwriteExisting: true);
    }

    /// <inheritdoc />
    protected override List<string> BuildFfmpegArguments(ConversionJob job, string outputPath)
    {
        var args = new List<string>
        {
            "-nostdin",
            "-hide_banner",
            "-loglevel", "error",
            "-y",
            "-i", OutputPathHelper.EnsureRooted(job.InputFilePath)
        };

        job.EncoderSettings.TryGetValue("bitrate", out string? bitrate);
        job.EncoderSettings.TryGetValue("bitDepth", out string? bitDepth);
        job.EncoderSettings.TryGetValue("compression", out string? compression);

        // Параметры, приходящие из настроек, проходят проверку по белому списку,
        // иначе значение может быть интерпретировано как дополнительная опция ffmpeg.
        switch (job.TargetFormat.ToUpperInvariant())
        {
            case "WAV":
                args.Add("-acodec");
                args.Add(bitDepth switch
                {
                    "16-bit" => "pcm_s16le",
                    "32-bit Float" => "pcm_f32le",
                    _ => "pcm_s24le"
                });

                // Частота дискретизации исходника сохраняется: принудительная
                // передискретизация искажает звук без необходимости.
                break;

            case "FLAC":
                args.Add("-acodec");
                args.Add("flac");

                if (int.TryParse(compression, out int flacLevel) && flacLevel is >= 0 and <= 12)
                {
                    args.Add("-compression_level");
                    args.Add(flacLevel.ToString(System.Globalization.CultureInfo.InvariantCulture));
                }

                break;

            case "OPUS":
                AddBitrate(args, "libopus", bitrate);
                break;

            case "MP3":
                AddBitrate(args, "libmp3lame", bitrate);
                break;

            case "AC3":
                AddBitrate(args, "ac3", bitrate);
                break;

            case "EAC3":
                AddBitrate(args, "eac3", bitrate);
                break;
        }

        args.Add(OutputPathHelper.EnsureRooted(outputPath));
        return args;
    }

    /// <summary>
    /// Добавляет кодек и битрейт, если значение битрейта соответствует ожидаемому формату.
    /// </summary>
    private static void AddBitrate(List<string> args, string codec, string? bitrate)
    {
        args.Add("-acodec");
        args.Add(codec);

        if (IsValidBitrate(bitrate))
        {
            args.Add("-b:a");
            args.Add(bitrate!);
        }
    }

    /// <summary>
    /// Проверяет, что значение битрейта имеет вид «числоk» или «числоM».
    /// </summary>
    private static bool IsValidBitrate(string? bitrate)
    {
        if (string.IsNullOrWhiteSpace(bitrate) || bitrate.Length is < 2 or > 8)
        {
            return false;
        }

        if (bitrate[^1] is not ('k' or 'K' or 'm' or 'M'))
        {
            return false;
        }

        return int.TryParse(
            bitrate.AsSpan(0, bitrate.Length - 1),
            System.Globalization.NumberStyles.Integer,
            System.Globalization.CultureInfo.InvariantCulture,
            out int value)
            && value > 0;
    }
}