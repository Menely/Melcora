namespace Leo.IncForge.Core.Abstractions;

/// <summary>
/// Структура данных прогресса загрузки.
/// Парсируется из стандартного вывода yt-dlp.
/// </summary>
public sealed record DownloadProgress
{
    /// <summary>
    /// Процент загрузки (0.0 - 100.0).
    /// </summary>
    public double Percent { get; init; }

    /// <summary>
    /// Скорость загрузки в виде строки (например, "4.5MiB/s").
    /// </summary>
    public string Speed { get; init; } = string.Empty;

    /// <summary>
    /// Оставшееся время в виде строки (например, "00:12").
    /// </summary>
    public string Eta { get; init; } = "--";

    /// <summary>
    /// Общий размер файла в виде строки (например, "1.5GiB").
    /// </summary>
    public string TotalSize { get; init; } = string.Empty;

    /// <summary>
    /// Строка текущего статуса (например, имя скачиваемого фрагмента).
    /// </summary>
    public string StatusLine { get; init; } = string.Empty;
}

/// <summary>
/// Определяет контракт для загрузки медиаконтента из интернета
/// с использованием инструмента yt-dlp.
/// </summary>
public interface IYtdlpService
{
    /// <summary>
    /// Асинхронно скачивает медиаконтент по заданному URL.
    /// </summary>
    /// <param name="url">URL страницы с видео (YouTube, VK, и т.д.).</param>
    /// <param name="outputDirectory">Директория для сохранения результата.</param>
    /// <param name="formatSelector">
    /// Строка выбора формата для yt-dlp (параметр -f).
    /// Например: "bestvideo+bestaudio/best" или "bestaudio".
    /// </param>
    /// <param name="audioConvertFormat">
    /// Если не null и не пуст — конвертировать аудио в этот формат
    /// (параметр --extract-audio --audio-format).
    /// Например: "mp3", "m4a", "flac".
    /// </param>
    /// <param name="progress">
    /// Получатель обновлений прогресса в реальном времени.
    /// </param>
    /// <param name="cancellationToken">Токен отмены.</param>
    /// <param name="extraFlags">Дополнительные аргументы командной строки yt-dlp.</param>
    /// <returns>Асинхронная задача.</returns>
    Task DownloadAsync(
        string url,
        string outputDirectory,
        string formatSelector,
        string? audioConvertFormat,
        IProgress<DownloadProgress> progress,
        CancellationToken cancellationToken,
        string? extraFlags = null);

    /// <summary>
    /// Получает метаданные о видео и доступных форматах.
    /// </summary>
    /// <param name="url">URL-адрес видео.</param>
    /// <param name="cancellationToken">Токен отмены.</param>
    /// <param name="extraFlags">Дополнительные аргументы командной строки yt-dlp (например, cookies).</param>
    /// <returns>Метаданные видео и форматы.</returns>
    Task<Leo.IncForge.Core.Models.VideoMetadata> GetVideoInfoAsync(
        string url,
        CancellationToken cancellationToken,
        string? extraFlags = null);
}
