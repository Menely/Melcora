using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using Leo.IncForge.Core.Entities;
using System;

namespace Leo.IncForge.Core.Abstractions;

/// <summary>
/// Интерфейс для сервиса извлечения потоков из медиаконтейнеров.
/// </summary>
public interface IExtractionService
{
    /// <summary>
    /// Асинхронно выполняет список заданий на извлечение.
    /// </summary>
    /// <param name="jobs">Список заданий для выполнения.</param>
    /// <param name="progress">Объект для передачи прогресса выполнения.</param>
    /// <param name="cancellationToken">Токен отмены.</param>
    /// <returns>Список результатов выполнения.</returns>
    Task<IReadOnlyList<ExtractionResult>> ExtractAsync(
        IEnumerable<ExtractionJob> jobs,
        IProgress<ExtractionProgress>? progress = null,
        CancellationToken cancellationToken = default);

    /// <summary>
    /// Асинхронно получает информацию о потоках внутри медиафайла.
    /// </summary>
    /// <param name="filePath">Путь к медиафайлу.</param>
    /// <param name="cancellationToken">Токен отмены.</param>
    /// <returns>Список потоков в файле.</returns>
    Task<IReadOnlyList<MediaStreamInfo>> GetMediaInfoAsync(
        string filePath,
        CancellationToken cancellationToken = default);
}
