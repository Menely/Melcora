namespace Leo.IncForge.App.Services;

using System;
using System.Diagnostics;
using System.IO;

using Microsoft.Extensions.Logging;

/// <summary>
/// Предоставляет кроссплатформенные методы для открытия файлов, каталогов
/// и выделения объектов в системном файловом менеджере.
/// </summary>
public static class FileLauncher
{
    /// <summary>
    /// Открывает каталог или файл в системном файловом менеджере по умолчанию.
    /// </summary>
    /// <param name="path">Путь к файлу или каталогу.</param>
    /// <param name="logger">Необязательный логгер для записи диагностических сообщений.</param>
    /// <returns><c>true</c>, если процесс файлового менеджера успешно запущен.</returns>
    public static bool OpenDirectory(string path, ILogger? logger = null)
    {
        if (string.IsNullOrWhiteSpace(path))
        {
            logger?.LogWarning("Попытка открыть пустой путь в файловом менеджере.");
            return false;
        }

        try
        {
            if (OperatingSystem.IsWindows())
            {
                ProcessStartInfo startInfo = new("explorer.exe", path)
                {
                    UseShellExecute = true
                };
                Process.Start(startInfo);
                return true;
            }

            if (OperatingSystem.IsMacOS())
            {
                Process.Start("open", path);
                return true;
            }

            if (OperatingSystem.IsLinux())
            {
                Process.Start("xdg-open", path);
                return true;
            }

            logger?.LogWarning("Открытие файлового менеджера не поддерживается на данной операционной системе.");
            return false;
        }
        catch (Exception ex)
        {
            logger?.LogError(ex, "Ошибка при открытии каталога в файловом менеджере: {Path}", path);
            return false;
        }
    }

    /// <summary>
    /// Открывает системный файловый менеджер с выделением указанного файла.
    /// </summary>
    /// <param name="filePath">Полный путь к целевому файлу.</param>
    /// <param name="logger">Необязательный логгер для записи диагностических сообщений.</param>
    /// <returns><c>true</c>, если процесс файлового менеджера успешно запущен.</returns>
    public static bool OpenFileLocation(string filePath, ILogger? logger = null)
    {
        if (string.IsNullOrWhiteSpace(filePath))
        {
            logger?.LogWarning("Попытка выделить пустой путь к файлу.");
            return false;
        }

        try
        {
            if (OperatingSystem.IsWindows())
            {
                ProcessStartInfo startInfo = new("explorer.exe", $"/select,\"{filePath}\"")
                {
                    UseShellExecute = true
                };
                Process.Start(startInfo);
                return true;
            }

            if (OperatingSystem.IsMacOS())
            {
                Process.Start("open", $"-R \"{filePath}\"");
                return true;
            }

            if (OperatingSystem.IsLinux())
            {
                string directory = Path.GetDirectoryName(filePath) ?? filePath;
                Process.Start("xdg-open", directory);
                return true;
            }

            logger?.LogWarning("Выделение файла в проводнике не поддерживается на данной ОС.");
            return false;
        }
        catch (Exception ex)
        {
            logger?.LogWarning(ex, "Ошибка при попытке открыть расположение файла: {FilePath}", filePath);
            return false;
        }
    }
}
