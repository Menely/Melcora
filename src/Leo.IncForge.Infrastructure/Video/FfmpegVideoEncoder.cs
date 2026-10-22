namespace Leo.IncForge.Infrastructure.Video;

using System;
using System.Collections.Generic;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Entities;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализует смену контейнера для видеофайлов через ffmpeg без перекодирования.
/// Поддерживаемые форматы: MKV, MP4, WEBM, AVI.
/// Аудиопоток копируется (copy) или удаляется (-an).
/// </summary>
public sealed class FfmpegVideoEncoder(
    IBinaryLocator binaryLocator,
    IProcessRunner processRunner,
    ILogger<FfmpegVideoEncoder> logger)
    : FfmpegEncoderBase(binaryLocator, processRunner, logger), IVideoEncoder
{
    private static readonly IReadOnlyList<string> _supportedFormats =
    [
        "MKV", "MP4", "WEBM", "AVI"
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
            "mkv" or "mp4" or "webm" or "avi" => "." + job.TargetFormat.ToLowerInvariant(),
            _ => ".mp4"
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
        bool copyAudio = job.EncoderSettings.TryGetValue("copyAudio", out string? copyAudioStr)
            && bool.TryParse(copyAudioStr, out bool parsed)
            && parsed;

        var args = new List<string>
        {
            "-nostdin",
            "-hide_banner",
            "-loglevel", "error",
            "-y",
            "-i", OutputPathHelper.EnsureRooted(job.InputFilePath),
            "-map", "0",
            "-c:v", "copy"
        };

        if (copyAudio)
        {
            args.Add("-c:a");
            args.Add("copy");
        }
        else
        {
            args.Add("-an");
        }

        args.Add(OutputPathHelper.EnsureRooted(outputPath));

        return args;
    }
}