namespace Leo.IncForge.Infrastructure.Common;

using System;
using System.Globalization;
using System.IO;
using System.Linq;

/// <summary>
/// Вспомогательные методы построения путей выходных файлов.
/// </summary>
public static class OutputPathHelper
{
    /// <summary>
    /// Строит путь выходного файла, не затирая уже существующий.
    /// При совпадении имён к базовому имени добавляется числовой суффикс.
    /// </summary>
    /// <param name="outputDirectory">Каталог назначения.</param>
    /// <param name="inputFilePath">Путь к исходному файлу (для определения базового имени).</param>
    /// <param name="extension">Расширение выходного файла (с точкой или без неё).</param>
    /// <param name="overwriteExisting">
    /// Если <c>true</c>, существующий файл будет перезаписан (поведение ffmpeg с ключом -y).
    /// </param>
    /// <returns>Путь, по которому можно безопасно записывать результат.</returns>
    public static string BuildOutputPath(
        string outputDirectory,
        string inputFilePath,
        string extension,
        bool overwriteExisting = false)
    {
        string normalizedExtension = extension.StartsWith('.') ? extension : "." + extension;
        string baseName = Path.GetFileNameWithoutExtension(inputFilePath);

        string candidate = Path.Combine(outputDirectory, baseName + normalizedExtension);

        if (overwriteExisting || !File.Exists(candidate))
        {
            return candidate;
        }

        for (int index = 1; index < 1000; index++)
        {
            string unique = string.Format(
                CultureInfo.InvariantCulture,
                "{0}_{1}{2}",
                baseName,
                index,
                normalizedExtension);

            candidate = Path.Combine(outputDirectory, unique);

            if (!File.Exists(candidate))
            {
                return candidate;
            }
        }

        // Крайний случай: добавляем метку времени, чтобы гарантированно получить уникальное имя.
        return Path.Combine(
            outputDirectory,
            string.Format(
                CultureInfo.InvariantCulture,
                "{0}_{1}{2}",
                baseName,
                DateTime.Now.ToString("HHmmssfff", CultureInfo.InvariantCulture),
                normalizedExtension));
    }

    /// <summary>
    /// Создаёт каталог, если он ещё не существует, и возвращает результат операции.
    /// </summary>
    /// <param name="directoryPath">Путь к каталогу.</param>
    /// <param name="error">Текст ошибки, если каталог не удалось создать.</param>
    /// <returns><c>true</c>, если каталог существует или был успешно создан.</returns>
    public static bool TryEnsureDirectory(string directoryPath, out string? error)
    {
        error = null;

        try
        {
            if (!string.IsNullOrWhiteSpace(directoryPath))
            {
                Directory.CreateDirectory(directoryPath);
            }

            return true;
        }
        catch (Exception ex) when (ex is IOException
                                   or UnauthorizedAccessException
                                   or ArgumentException
                                   or NotSupportedException)
        {
            error = $"Не удалось подготовить папку назначения «{directoryPath}»: {ex.Message}";
            return false;
        }
    }

    /// <summary>
    /// Возвращает путь в абсолютном виде.
    /// Внешние инструменты разбирают командную строку самостоятельно, и относительный
    /// путь, начинающийся с дефиса, был бы принят за имя опции.
    /// </summary>
    /// <param name="path">Исходный путь.</param>
    /// <returns>Абсолютный путь либо исходное значение, если оно некорректно.</returns>
    public static string EnsureRooted(string path)
    {
        if (string.IsNullOrWhiteSpace(path))
        {
            return path;
        }

        try
        {
            return Path.GetFullPath(path);
        }
        catch (Exception ex) when (ex is ArgumentException or NotSupportedException or PathTooLongException)
        {
            return path;
        }
    }

    /// <summary>
    /// Обрезает текст до указанной длины, добавляя многоточие.
    /// Используется для ограничения размера сообщений об ошибках, попадающих в интерфейс.
    /// </summary>
    /// <param name="text">Исходный текст.</param>
    /// <param name="maxLength">Максимальная длина результата.</param>
    /// <returns>Обрезанный текст.</returns>
    public static string Truncate(string? text, int maxLength)
    {
        if (string.IsNullOrEmpty(text))
        {
            return string.Empty;
        }

        if (text.Length <= maxLength)
        {
            return text;
        }

        return string.Concat(text.AsSpan(0, maxLength), "… (вывод обрезан)");
    }
}