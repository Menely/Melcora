namespace Leo.IncForge.Core.Entities;

/// <summary>
/// Представляет промежуточный прогресс выполнения задания конвертации.
/// Используется совместно с <see cref="IProgress{T}"/> для обновления UI.
/// </summary>
/// <param name="JobId">Идентификатор текущего задания.</param>
/// <param name="FileName">Имя обрабатываемого в данный момент файла.</param>
/// <param name="PercentComplete">Процент выполнения (0–100).</param>
/// <param name="CompletedJobs">Количество завершённых заданий в очереди.</param>
/// <param name="TotalJobs">Общее количество заданий в очереди.</param>
public sealed record ConversionProgress(
    Guid JobId,
    string FileName,
    double PercentComplete,
    int CompletedJobs,
    int TotalJobs);
