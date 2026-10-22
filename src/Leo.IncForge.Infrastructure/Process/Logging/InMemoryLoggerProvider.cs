namespace Leo.IncForge.Infrastructure.Process.Logging;

using Leo.IncForge.Core.Abstractions;

using Microsoft.Extensions.Logging;

/// <summary>
/// Провайдер, перенаправляющий все записи <see cref="ILogger"/> в журнал приложения.
/// </summary>
public sealed class InMemoryLoggerProvider : ILoggerProvider
{
    private readonly ILogService _logService;
    private readonly LogLevel _minimumLevel;

    /// <summary>
    /// Инициализирует экземпляр <see cref="InMemoryLoggerProvider"/>.
    /// </summary>
    /// <param name="logService">Журнал приложения.</param>
    /// <param name="minimumLevel">Минимальный уровень, попадающий в журнал.</param>
    public InMemoryLoggerProvider(ILogService logService, LogLevel minimumLevel)
    {
        _logService = logService;
        _minimumLevel = minimumLevel;
    }

    /// <inheritdoc />
    public ILogger CreateLogger(string categoryName)
        => new InMemoryLogger(categoryName, _logService, _minimumLevel);

    /// <inheritdoc />
    public void Dispose()
    {
        // Освобождение ресурсов провайдера не требуется.
    }
}