using System.Threading;
using System.Threading.Tasks;
using Leo.IncForge.Core.Models;

namespace Leo.IncForge.Core.Abstractions;

/// <summary>
/// Определяет контракт сервиса глубокой аналитики медиафайлов через ffprobe.
/// </summary>
public interface IMediaInfoService
{
    /// <summary>
    /// Асинхронно анализирует структура медиафайла и возвращает детальный отчёт.
    /// </summary>
    /// <param name="filePath">Абсолютный путь к файлу.</param>
    /// <param name="cancellationToken">Токен отмены операции.</param>
    /// <returns>Детальный объект <see cref="MediaInfoDetails"/>.</returns>
    Task<MediaInfoDetails> AnalyzeAsync(
        string filePath,
        CancellationToken cancellationToken = default);
}
