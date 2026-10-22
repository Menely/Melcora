namespace Leo.IncForge.Infrastructure.Images;

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Text.RegularExpressions;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Entities;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализует конвертацию изображений через ImageMagick CLI.
/// </summary>
public sealed partial class ImageMagickEncoder(
    IBinaryLocator binaryLocator,
    IProcessRunner processRunner,
    ILogger<ImageMagickEncoder> logger) : IImageEncoder
{
    private static readonly IReadOnlyList<string> _supportedFormats =
    [
        "JPG", "JPEG", "PNG", "WEBP", "AVIF", "BMP", "HEIC"
    ];

    /// <summary>
    /// Таймаут одной операции конвертации изображения.
    /// </summary>
    private static readonly TimeSpan EncodingTimeout = TimeSpan.FromMinutes(15);

    /// <summary>
    /// Регулярное выражение для разбора процента из вывода ImageMagick.
    /// </summary>
    [GeneratedRegex(@"^\s*(\d{1,3})%")]
    private static partial Regex ProgressPattern();

    private readonly IBinaryLocator _binaryLocator = binaryLocator;
    private readonly IProcessRunner _processRunner = processRunner;
    private readonly ILogger<ImageMagickEncoder> _logger = logger;

    /// <inheritdoc />
    public IReadOnlyList<string> SupportedFormats => _supportedFormats;

    /// <inheritdoc />
    public bool Supports(string format)
        => _supportedFormats.Contains(format, StringComparer.OrdinalIgnoreCase);

    /// <inheritdoc />
    public async Task<ConversionResult> EncodeAsync(
        ConversionJob job,
        IProgress<ConversionProgress> progress,
        CancellationToken cancellationToken)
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

        string magickPath;
        try
        {
            magickPath = _binaryLocator.GetImageMagickPath();
        }
        catch (Exception ex) when (ex is FileNotFoundException or DirectoryNotFoundException)
        {
            return ConversionResult.Failure(
                job.Id,
                "ImageMagick не найден. Проверьте наличие папки tools/imagemagick.",
                TimeSpan.Zero);
        }

        string outputPath = BuildOutputPath(job);
        List<string> arguments = BuildMagickArguments(job, outputPath);

        string fileName = Path.GetFileName(job.InputFilePath);
        Stopwatch stopwatch = Stopwatch.StartNew();
        double lastReportedPercent = -1;

        void OnOutputLine(string line)
        {
            Match match = ProgressPattern().Match(line);
            if (!match.Success
                || !double.TryParse(
                    match.Groups[1].Value,
                    NumberStyles.Integer,
                    CultureInfo.InvariantCulture,
                    out double percent))
            {
                return;
            }

            if (percent <= lastReportedPercent)
            {
                return;
            }

            lastReportedPercent = percent;

            progress.Report(new ConversionProgress(
                JobId: job.Id,
                FileName: fileName,
                PercentComplete: percent,
                CompletedJobs: 0,
                TotalJobs: 1));
        }

        ProcessRunResult result;
        try
        {
            result = await _processRunner.RunAsync(
                executablePath: magickPath,
                arguments: arguments,
                cancellationToken: cancellationToken,
                onOutputReceived: OnOutputLine,
                timeout: EncodingTimeout).ConfigureAwait(false);
        }
        catch (TimeoutException ex)
        {
            stopwatch.Stop();
            _logger.LogError(ex, "Превышено время конвертации изображения {File}", job.InputFilePath);
            return ConversionResult.Failure(job.Id, ex.Message, stopwatch.Elapsed);
        }

        stopwatch.Stop();

        if (!result.IsSuccess)
        {
            return ConversionResult.Failure(
                job.Id,
                $"ImageMagick завершился с кодом {result.ExitCode}: " +
                OutputPathHelper.Truncate(result.StandardError, 2000),
                stopwatch.Elapsed);
        }

        if (!File.Exists(outputPath))
        {
            return ConversionResult.Failure(
                job.Id,
                $"ImageMagick завершился без ошибки, но файл результата не создан: {outputPath}",
                stopwatch.Elapsed);
        }

        progress.Report(new ConversionProgress(
            JobId: job.Id,
            FileName: fileName,
            PercentComplete: 100,
            CompletedJobs: 1,
            TotalJobs: 1));

        return ConversionResult.Success(job.Id, outputPath, stopwatch.Elapsed);
    }

    /// <summary>
    /// Строит путь выходного файла.
    /// </summary>
    private static string BuildOutputPath(ConversionJob job)
    {
        string extension = "." + job.TargetFormat.ToLowerInvariant();

        return OutputPathHelper.BuildOutputPath(
            job.OutputDirectory,
            job.InputFilePath,
            extension,
            overwriteExisting: true);
    }

    /// <summary>
    /// Формирует список аргументов ImageMagick.
    /// </summary>
    private static List<string> BuildMagickArguments(ConversionJob job, string outputPath)
    {
        // Флаг -monitor включает построчный вывод прогресса в stderr.
        var args = new List<string>
        {
            "-monitor",
            OutputPathHelper.EnsureRooted(job.InputFilePath)
        };

        if (job.EncoderSettings.TryGetValue("PhotoQuality", out string? qualityStr)
            && int.TryParse(qualityStr, NumberStyles.Integer, CultureInfo.InvariantCulture, out int quality)
            && quality is >= 1 and <= 100)
        {
            args.Add("-quality");
            args.Add(quality.ToString(CultureInfo.InvariantCulture));
        }

        if (job.TargetFormat.Equals("WEBP", StringComparison.OrdinalIgnoreCase)
            && job.EncoderSettings.TryGetValue("IsWebpLossless", out string? isLosslessStr)
            && bool.TryParse(isLosslessStr, out bool isLossless)
            && isLossless)
        {
            args.Add("-define");
            args.Add("webp:lossless=true");
        }

        args.Add(OutputPathHelper.EnsureRooted(outputPath));

        return args;
    }
}