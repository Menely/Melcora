namespace Leo.IncForge.Core.Abstractions;

/// <summary>
/// Определяет контракт для поиска путей к бинарным инструментам.
/// Реализация выполняет самовосстанавливающееся обнаружение:
/// сначала ищет рядом с исполняемым файлом, затем обходит дерево вверх.
/// </summary>
public interface IBinaryLocator
{
    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу ffmpeg.
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetFfmpegPath();

    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу ffprobe.
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetFfprobePath();

    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу qaac64.
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetQaacPath();

    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу refalac64 (для ALAC).
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetRefalacPath();

    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу mkvmerge.
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetMkvmergePath();

    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу magick.
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetImageMagickPath();

    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу soffice (LibreOffice).
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetLibreOfficePath();

    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу yt-dlp.exe.
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetYtdlpPath();

    /// <summary>
    /// Возвращает абсолютный путь к исполняемому файлу deno.exe.
    /// </summary>
    /// <exception cref="FileNotFoundException">
    /// Выбрасывается, если исполняемый файл не найден.
    /// </exception>
    string GetDenoPath();
}
