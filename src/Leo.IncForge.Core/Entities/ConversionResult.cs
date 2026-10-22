namespace Leo.IncForge.Core.Entities;

/// <summary>
/// Представляет результат выполнения одного задания конвертации.
/// </summary>
/// <param name="JobId">Идентификатор задания, к которому относится результат.</param>
/// <param name="IsSuccess">Признак успешного завершения конвертации.</param>
/// <param name="OutputFilePath">Абсолютный путь к выходному файлу (null при ошибке).</param>
/// <param name="ErrorMessage">Сообщение об ошибке (null при успехе).</param>
/// <param name="Duration">Длительность выполнения задания.</param>
public sealed record ConversionResult(
    Guid JobId,
    bool IsSuccess,
    string? OutputFilePath,
    string? ErrorMessage,
    TimeSpan Duration)
{
    /// <summary>
    /// Создаёт успешный результат конвертации.
    /// </summary>
    public static ConversionResult Success(Guid jobId, string outputFilePath, TimeSpan duration)
        => new(jobId, IsSuccess: true, outputFilePath, ErrorMessage: null, duration);

    /// <summary>
    /// Создаёт результат с ошибкой конвертации.
    /// </summary>
    public static ConversionResult Failure(Guid jobId, string errorMessage, TimeSpan duration)
        => new(jobId, IsSuccess: false, OutputFilePath: null, errorMessage, duration);
}
