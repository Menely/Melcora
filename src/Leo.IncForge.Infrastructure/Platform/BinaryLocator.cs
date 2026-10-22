namespace Leo.IncForge.Infrastructure.Platform;

using System;
using System.IO;

using Leo.IncForge.Core.Abstractions;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализует самовосстанавливающееся обнаружение бинарных инструментов.
/// Алгоритм поиска:
///   1. Ищет подпапку tools/ рядом с исполняемым файлом (продакшн).
///   2. Обходит дерево директорий вверх до корня диска (режим разработки).
/// </summary>
public sealed class BinaryLocator : IBinaryLocator
{
    private readonly ILogger<BinaryLocator> _logger;
    private readonly Lazy<string?> _toolsRoot;

    public BinaryLocator(ILogger<BinaryLocator> logger)
    {
        _logger = logger;
        _toolsRoot = new Lazy<string?>(() => DiscoverToolsRoot(_logger));
    }

    private string? ToolsRoot => _toolsRoot.Value;

    /// <summary>
    /// Возвращает расширение исполняемого файла в зависимости от платформы.
    /// </summary>
    private static string ExecutableExtension => OperatingSystem.IsWindows() ? ".exe" : string.Empty;

    /// <summary>
    /// Формирует платформозависимое имя бинарного файла.
    /// </summary>
    private static string GetExeName(string baseName) => $"{baseName}{ExecutableExtension}";

    /// <inheritdoc />
    public string GetFfmpegPath()
        => ResolveToolCandidates("ffmpeg", "a-ffmpeg", "lif-ffmpeg", "ffmpeg");

    /// <inheritdoc />
    public string GetFfprobePath()
        => ResolveToolCandidates("ffmpeg", "a-ffprobe", "lif-ffprobe", "ffprobe");

    /// <inheritdoc />
    public string GetQaacPath()
        => ResolveToolPath(Path.Combine("qaac", GetExeName("qaac64")));

    /// <inheritdoc />
    public string GetRefalacPath()
        => ResolveToolPath(Path.Combine("qaac", GetExeName("refalac64")));

    /// <inheritdoc />
    public string GetMkvmergePath()
        => ResolveToolPath(Path.Combine("mkvmerge", GetExeName("mkvmerge")));

    /// <inheritdoc />
    public string GetImageMagickPath()
        => ResolveToolPath(Path.Combine("imagemagick", GetExeName("magick")));

    /// <inheritdoc />
    public string GetYtdlpPath()
        => ResolveToolPath(Path.Combine("yt-dlp", GetExeName("yt-dlp")));

    /// <inheritdoc />
    public string GetDenoPath()
        => ResolveToolPath(Path.Combine("deno", GetExeName("deno")));

    /// <inheritdoc />
    public string GetLibreOfficePath()
    {
        string exeName = GetExeName("soffice");
        string? root = ToolsRoot;
        string? localPath = null;

        if (root is not null)
        {
            localPath = Path.Combine(root, "libreoffice", "program", exeName);
            if (File.Exists(localPath))
            {
                return localPath;
            }
        }

        // Поиск в стандартных системных каталогах в зависимости от ОС
        string[] candidatePaths = OperatingSystem.IsWindows()
            ?
            [
                Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                    "LibreOffice",
                    "program",
                    "soffice.exe"),
                @"C:\Program Files\LibreOffice\program\soffice.exe",
                @"C:\Program Files (x86)\LibreOffice\program\soffice.exe"
            ]
            : OperatingSystem.IsMacOS()
                ?
                [
                    "/Applications/LibreOffice.app/Contents/MacOS/soffice",
                    "/usr/local/bin/soffice"
                ]
                :
                [
                    "/usr/bin/soffice",
                    "/usr/local/bin/soffice",
                    "/usr/bin/libreoffice"
                ];

        foreach (string candidate in candidatePaths)
        {
            if (File.Exists(candidate))
            {
                _logger.LogInformation("Используется системно установленный LibreOffice: {Path}", candidate);
                return candidate;
            }
        }

        _logger.LogError(
            "LibreOffice не найден ни локально ({LocalPath}), ни в системных каталогах.",
            localPath ?? "каталог tools/ не найден");
        throw new FileNotFoundException(
            "LibreOffice не найден. Запустите scripts/Install-Dependencies.ps1 или установите его в систему.",
            localPath ?? exeName);
    }

    /// <summary>
    /// Разрешает путь к инструменту, перебирая имена кандидатов в подкаталоге tools/.
    /// </summary>
    private string ResolveToolCandidates(string subDirectory, params string[] candidateBaseNames)
    {
        string? root = ToolsRoot;
        if (root is null)
        {
            _logger.LogError("Папка tools/ отсутствует. Инструмент в {SubDirectory} недоступен.", subDirectory);
            throw new FileNotFoundException(
                $"Папка tools/ не найдена. Инструменты в '{subDirectory}' недоступны.",
                subDirectory);
        }

        string dirPath = Path.Combine(root, subDirectory);
        foreach (string baseName in candidateBaseNames)
        {
            string fullPath = Path.Combine(dirPath, GetExeName(baseName));
            if (File.Exists(fullPath))
            {
                return fullPath;
            }
        }

        _logger.LogError(
            "Бинарный инструмент не найден среди кандидатов в {DirPath}: {Candidates}",
            dirPath,
            string.Join(", ", candidateBaseNames));

        throw new FileNotFoundException(
            $"Бинарный инструмент не найден в {dirPath} среди кандидатов: {string.Join(", ", candidateBaseNames)}.",
            Path.Combine(dirPath, GetExeName(candidateBaseNames[0])));
    }

    /// <summary>
    /// Строит полный путь к инструменту и проверяет его существование.
    /// </summary>
    /// <param name="relativePath">Относительный путь от корня tools/.</param>
    /// <param name="fallbackFileName">Необязательное альтернативное имя файла в том же каталоге.</param>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если файл не найден по построенному пути.
    /// </exception>
    private string ResolveToolPath(string relativePath, string? fallbackFileName = null)
    {
        string? root = ToolsRoot;
        if (root is null)
        {
            _logger.LogError("Папка tools/ отсутствует. Инструмент недоступен: {RelativePath}", relativePath);
            throw new FileNotFoundException(
                $"Папка tools/ не найдена. Инструмент '{relativePath}' недоступен. " +
                "Убедитесь, что папка tools/ присутствует рядом с приложением.",
                relativePath);
        }

        string fullPath = Path.Combine(root, relativePath);

        if (File.Exists(fullPath))
        {
            return fullPath;
        }

        if (fallbackFileName is not null)
        {
            string directory = Path.GetDirectoryName(fullPath) ?? root;
            string fallbackPath = Path.Combine(directory, fallbackFileName);
            if (File.Exists(fallbackPath))
            {
                return fallbackPath;
            }
        }

        _logger.LogError("Бинарный инструмент не найден по пути: {FullPath}", fullPath);

        throw new FileNotFoundException(
            $"Бинарный инструмент не найден: {fullPath}. " +
            $"Убедитесь, что папка tools/ присутствует рядом с приложением.",
            fullPath);
    }

    /// <summary>
    /// Выполняет поиск директории tools/ двумя методами:
    /// сначала рядом с исполняемым файлом, затем обходом вверх по дереву.
    /// </summary>
    private static string? DiscoverToolsRoot(ILogger<BinaryLocator> logger)
    {
        // Метод 1: рядом с исполняемым файлом (продакшн / Release)
        string baseDir = AppDomain.CurrentDomain.BaseDirectory;
        string candidate = Path.Combine(baseDir, "tools");

        if (Directory.Exists(candidate))
        {
            logger.LogDebug(
                "Папка tools/ найдена рядом с исполняемым файлом: {Candidate}",
                candidate);
            return candidate;
        }

        // Метод 2: обход дерева вверх (режим разработки, Debug)
        logger.LogDebug(
            "Папка tools/ не найдена рядом с исполняемым файлом. " +
            "Начинаем обход дерева вверх от: {BaseDir}",
            baseDir);

        DirectoryInfo? current = new(baseDir);
        while (current is not null)
        {
            string traverseCandidate = Path.Combine(current.FullName, "tools");

            if (Directory.Exists(traverseCandidate))
            {
                logger.LogDebug(
                    "Папка tools/ найдена при обходе вверх: {Candidate}",
                    traverseCandidate);
                return traverseCandidate;
            }

            current = current.Parent;
        }

        logger.LogWarning(
            "Папка tools/ не найдена ни рядом с исполняемым файлом, ни в родительских директориях. " +
            "Некоторые функции программы потребуют установки зависимостей.");
        return null;
    }
}
