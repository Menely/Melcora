namespace Leo.IncForge.Core.Entities;

/// <summary>
/// Представляет прогресс выполнения задания извлечения.
/// </summary>
/// <param name="JobId">Уникальный идентификатор задания.</param>
/// <param name="FileName">Название обрабатываемого файла.</param>
/// <param name="PercentComplete">Процент выполнения для конкретного файла (0.0 - 100.0).</param>
/// <param name="CompletedJobs">Количество завершенных заданий.</param>
public sealed record ExtractionProgress(
    Guid JobId,
    string FileName,
    double PercentComplete,
    int CompletedJobs);
