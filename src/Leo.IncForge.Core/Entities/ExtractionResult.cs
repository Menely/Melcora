namespace Leo.IncForge.Core.Entities;

/// <summary>
/// Результат выполнения задания извлечения.
/// </summary>
/// <param name="JobId">Идентификатор исходного задания.</param>
/// <param name="IsSuccess">Флаг успешного выполнения.</param>
/// <param name="ErrorMessage">Сообщение об ошибке (пусто, если успех).</param>
public sealed record ExtractionResult(
    Guid JobId,
    bool IsSuccess,
    string ErrorMessage = "");
