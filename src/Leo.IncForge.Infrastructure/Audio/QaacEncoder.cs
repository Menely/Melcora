namespace Leo.IncForge.Infrastructure.Audio;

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
/// Реализует кодирование аудио через qaac64.exe (QAAC) и refalac64.exe (ALAC).
/// Поддерживаемые форматы: QAAC, ALAC.
/// </summary>
public sealed partial class QaacEncoder(
    IBinaryLocator binaryLocator,
    IProcessRunner processRunner,
    ILogger<QaacEncoder> logger) : IAudioEncoder
{
    private static readonly IReadOnlyList<string> _supportedFormats =
    [
        "QAAC", "ALAC"
    ];

    /// <summary>
    /// Таймаут одной операции кодирования.
    /// </summary>
    private static readonly TimeSpan EncodingTimeout = TimeSpan.FromHours(2);

    /// <summary>
    /// Разбор процента из вывода qaac вида «[12.3%]».
    /// </summary>
    [GeneratedRegex(@"^\s*\[\s*(\d{1,3}(?:[.,]\d+)?)\s*%\]")]
    private static partial Regex ProgressPattern();

    private readonly IBinaryLocator _binaryLocator = binaryLocator;
    private readonly IProcessRunner _processRunner = processRunner;
    private readonly ILogger<QaacEncoder> _logger = logger;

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

        bool isAlac = string.Equals(job.TargetFormat, "ALAC", StringComparison.OrdinalIgnoreCase);

        string encoderPath;
        try
        {
            encoderPath = isAlac
                ? _binaryLocator.GetRefalacPath()
                : _binaryLocator.GetQaacPath();
        }
        catch (Exception ex) when (ex is FileNotFoundException or DirectoryNotFoundException)
        {
            return ConversionResult.Failure(
                job.Id,
                "QAAC/ALAC не найдены. Проверьте наличие папки tools/qaac.",
                TimeSpan.Zero);
        }

        string outputPath = OutputPathHelper.BuildOutputPath(
            job.OutputDirectory,
            job.InputFilePath,
            ".m4a");

        List<string> arguments = BuildQaacArguments(job, outputPath, isAlac);

        string fileName = Path.GetFileName(job.InputFilePath);
        Stopwatch stopwatch = Stopwatch.StartNew();
        double lastReportedPercent = -1;

        void OnOutputLine(string line)
        {
            double percent = ParseQaacProgress(line);
            if (percent < 0 || percent <= lastReportedPercent)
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
                executablePath: encoderPath,
                arguments: arguments,
                cancellationToken: cancellationToken,
                onOutputReceived: OnOutputLine,
                timeout: EncodingTimeout).ConfigureAwait(false);
        }
        catch (TimeoutException ex)
        {
            stopwatch.Stop();
            _logger.LogError(ex, "Превышено время кодирования файла {File}", job.InputFilePath);
            return ConversionResult.Failure(job.Id, ex.Message, stopwatch.Elapsed);
        }

        stopwatch.Stop();

        if (!result.IsSuccess)
        {
            return ConversionResult.Failure(
                job.Id,
                $"QAAC завершился с кодом {result.ExitCode}: " +
                OutputPathHelper.Truncate(result.StandardError, 2000),
                stopwatch.Elapsed);
        }

        if (!File.Exists(outputPath))
        {
            return ConversionResult.Failure(
                job.Id,
                $"QAAC завершился без ошибки, но файл результата не создан: {outputPath}",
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
    /// Формирует список аргументов qaac/refalac.
    /// </summary>
    private static List<string> BuildQaacArguments(
        ConversionJob job,
        string outputPath,
        bool isAlac)
    {
        var args = new List<string>();

        if (!isAlac)
        {
            // True VBR и высокое качество кодирования.
            args.Add("--tvbr");
            args.Add(ResolveVbrQuality(job.EncoderSettings));
            args.Add("--quality");
            args.Add("2");
        }

        // Разделитель -- не используется: после него все последующие аргументы
        // (включая -o и путь) трактуются именами файлов. Вместо этого пути
        // передаются в абсолютном виде и не могут начинаться с дефиса.
        args.Add(OutputPathHelper.EnsureRooted(job.InputFilePath));
        args.Add("-o");
        args.Add(OutputPathHelper.EnsureRooted(outputPath));

        return args;
    }

    /// <summary>
    /// Преобразует строковое значение качества из настроек в числовой параметр qaac.
    /// </summary>
    private static string ResolveVbrQuality(IReadOnlyDictionary<string, string> encoderSettings)
    {
        if (!encoderSettings.TryGetValue("quality", out string? quality)
            || string.IsNullOrWhiteSpace(quality))
        {
            return "127";
        }

        string[] parts = quality.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        bool isVbr = parts.Length > 0
            && parts[0].Equals("VBR", StringComparison.OrdinalIgnoreCase);

        string number = parts.Length > 0 ? parts[^1] : parts[0];

        if (!isVbr || !int.TryParse(number, NumberStyles.Integer, CultureInfo.InvariantCulture, out int value))
        {
            return "127";
        }

        // Допустимый диапазон True VBR — 0…254.
        return Math.Clamp(value, 0, 254).ToString(CultureInfo.InvariantCulture);
    }

    /// <summary>
    /// Разбирает процент выполнения из строки вывода qaac.
    /// </summary>
    internal static double ParseQaacProgress(string line)
    {
        Match match = ProgressPattern().Match(line);
        if (!match.Success)
        {
            return -1;
        }

        string value = match.Groups[1].Value.Replace(',', '.');

        return double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out double percent)
            ? Math.Clamp(percent, 0, 100)
            : -1;
    }
}