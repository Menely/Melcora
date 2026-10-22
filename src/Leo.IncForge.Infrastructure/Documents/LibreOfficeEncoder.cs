namespace Leo.IncForge.Infrastructure.Documents;

using Leo.IncForge.Core.Abstractions;

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Threading;


using Leo.IncForge.Core.Entities;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализует конвертацию документов через LibreOffice (soffice.exe).
/// </summary>
public sealed class LibreOfficeEncoder(
    IBinaryLocator binaryLocator,
    IProcessRunner processRunner,
    ILogger<LibreOfficeEncoder> logger,
    IAppPaths appPaths) : IDocumentEncoder
{
    private static readonly IReadOnlyList<string> _supportedFormats =
    [
        "PDF", "DOCX", "DOC"
    ];

    /// <summary>
    /// Таймаут одной операции конвертации документа.
    /// </summary>
    private static readonly TimeSpan EncodingTimeout = TimeSpan.FromMinutes(10);

    /// <summary>
    /// Форматы, в которые LibreOffice умеет конвертировать.
    /// Используются для проверки значения, попавшего из настроек.
    /// </summary>
    private static readonly HashSet<string> AllowedTargets = new(StringComparer.OrdinalIgnoreCase)
    {
        "pdf", "docx", "doc"
    };

    private readonly IBinaryLocator _binaryLocator = binaryLocator;
    private readonly IProcessRunner _processRunner = processRunner;
    private readonly ILogger<LibreOfficeEncoder> _logger = logger;
    private readonly IAppPaths appPaths = appPaths;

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

        string sofficePath;
        try
        {
            sofficePath = _binaryLocator.GetLibreOfficePath();
        }
        catch (Exception ex) when (ex is FileNotFoundException or DirectoryNotFoundException)
        {
            return ConversionResult.Failure(
                job.Id,
                "LibreOffice не найден. Установите его или поместите в папку tools/libreoffice.",
                TimeSpan.Zero);
        }

        string extension = "." + job.TargetFormat.ToLowerInvariant();
        string outputPath = OutputPathHelper.BuildOutputPath(
            job.OutputDirectory,
            job.InputFilePath,
            extension);

        // LibreOffice использует собственное имя выходного файла (базовое имя источника),
        // поэтому путь вычисляется заранее, а фактический результат проверяется после запуска.
        string expectedPath = Path.Combine(
            job.OutputDirectory,
            Path.GetFileNameWithoutExtension(job.InputFilePath) + extension);

        List<string> arguments = BuildLibreOfficeArguments(job, extension, out string profileDirectory);

        string fileName = Path.GetFileName(job.InputFilePath);
        Stopwatch stopwatch = Stopwatch.StartNew();

        ProcessRunResult result;
        try
        {
            result = await _processRunner.RunAsync(
                executablePath: sofficePath,
                arguments: arguments,
                cancellationToken: cancellationToken,
                timeout: EncodingTimeout).ConfigureAwait(false);
        }
        catch (TimeoutException ex)
        {
            stopwatch.Stop();
            _logger.LogError(ex, "Превышено время конвертации документа {File}", job.InputFilePath);
            return ConversionResult.Failure(job.Id, ex.Message, stopwatch.Elapsed);
        }
        finally
        {
            // Изолированный профиль создаётся на каждый запуск и содержит
            // служебные файлы LibreOffice. Без удаления каталог %TEMP%
            // пользователя разрастается при пакетной конвертации.
            DeleteProfileDirectory(profileDirectory);
        }

        stopwatch.Stop();

        if (!result.IsSuccess)
        {
            return ConversionResult.Failure(
                job.Id,
                $"LibreOffice завершился с кодом {result.ExitCode}: " +
                OutputPathHelper.Truncate(result.StandardError, 2000),
                stopwatch.Elapsed);
        }

        // Код 0 не гарантирует конвертацию: при зависшем профиле пользователя
        // soffice завершается успешно, ничего не создав.
        string? producedPath = ResolveProducedFile(expectedPath, outputPath, extension);

        if (producedPath is null)
        {
            return ConversionResult.Failure(
                job.Id,
                "LibreOffice завершился без ошибки, но файл результата не создан. " +
                "Проверьте, не запущен ли LibreOffice в фоне (зависший профиль блокирует конвертацию).",
                stopwatch.Elapsed);
        }

        progress.Report(new ConversionProgress(
            JobId: job.Id,
            FileName: fileName,
            PercentComplete: 100,
            CompletedJobs: 1,
            TotalJobs: 1));

        return ConversionResult.Success(job.Id, producedPath, stopwatch.Elapsed);
    }

    /// <summary>
    /// Определяет фактический путь созданного файла.
    /// </summary>
    private static string? ResolveProducedFile(string expectedPath, string uniquePath, string extension)
    {
        if (File.Exists(expectedPath))
        {
            return expectedPath;
        }

        if (File.Exists(uniquePath))
        {
            return uniquePath;
        }

        // LibreOffice может снять расширение «.doc» при конвертации в docx и наоборот —
        // ищем по базовому имени с любым расширением.
        string baseName = Path.GetFileNameWithoutExtension(expectedPath);
        string? fallback = new DirectoryInfo(Path.GetDirectoryName(expectedPath) ?? ".")
            .EnumerateFiles($"{baseName}.*")
            .FirstOrDefault()?.FullName;

        return fallback is not null && !fallback.EndsWith(extension, StringComparison.OrdinalIgnoreCase)
            ? fallback
            : null;
    }

    /// <summary>
    /// Формирует список аргументов LibreOffice.
    /// </summary>
    /// <param name="job">Описание задания.</param>
    /// <param name="extension">Расширение выходного файла.</param>
    /// <param name="profileDirectory">
    /// Каталог изолированного профиля, который вызывающий обязан удалить
    /// после завершения процесса.
    /// </param>
    private List<string> BuildLibreOfficeArguments(
        ConversionJob job,
        string extension,
        out string profileDirectory)
    {
        string targetExt = extension.TrimStart('.');

        // Значение проходит проверку по белому списку, чтобы строка из настроек
        // не могла быть интерпретирована как дополнительные аргументы.
        if (!AllowedTargets.Contains(targetExt))
        {
            targetExt = "pdf";
        }

        // Изолированный профиль: без этого параметра зависший lock-файл профиля
        // пользователя приводит к «успешному» завершению без конвертации.
// Каталог профиля задаётся явно: системный %TEMP% на другой машине
    // или в другом сеансе может быть недоступен для записи, из-за чего
    // headless-режим не запускался бы вообще. Временный профиль очищается
    // после работы, поэтому постоянные данные он не оставляет.
    profileDirectory = Path.Combine(
    appPaths.TempDirectory,
    "LibreOffice",
    Guid.NewGuid().ToString("N"));

        return
        [
            $"-env:UserInstallation={new Uri(profileDirectory).AbsoluteUri}",
            "--headless",
            "--nologo",
            "--nodefault",
            "--nolockcheck",
            "--norestore",
            "--convert-to", targetExt,
            "--outdir", OutputPathHelper.EnsureRooted(job.OutputDirectory),
            OutputPathHelper.EnsureRooted(job.InputFilePath)
        ];
    }

    /// <summary>
    /// Удаляет каталог изолированного профиля вместе со служебными файлами.
    /// </summary>
    private void DeleteProfileDirectory(string profileDirectory)
    {
        try
        {
            if (Directory.Exists(profileDirectory))
            {
                Directory.Delete(profileDirectory, recursive: true);
            }
        }
        catch (Exception ex)
        {
            // Профиль может быть занят завершающимся процессом LibreOffice.
            // Удаление не критично: каталог одноразовый и находится во временной папке.
            _logger.LogWarning(
                ex,
                "Не удалось удалить временный профиль LibreOffice: {ProfileDirectory}",
                profileDirectory);
        }
    }
}