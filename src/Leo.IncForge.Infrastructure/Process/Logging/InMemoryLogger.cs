namespace Leo.IncForge.Infrastructure.Process.Logging;

using System;

using Leo.IncForge.Core.Abstractions;

using Microsoft.Extensions.Logging;

/// <summary>
/// Адаптер <see cref="ILogger"/>, перенаправляющий записи Microsoft.Extensions.Logging
/// в единый журнал приложения.
/// </summary>
/// <param name="categoryName">Имя категории (пространство имён класса).</param>
/// <param name="logService">Журнал приложения.</param>
/// <param name="minimumLevel">Минимальный уровень, попадающий в журнал.</param>
public sealed class InMemoryLogger : ILogger
{
    private readonly string _categoryName;
    private readonly ILogService _logService;
    private readonly LogLevel _minimumLevel;

    /// <summary>
    /// Инициализирует экземпляр <see cref="InMemoryLogger"/>.
    /// </summary>
    public InMemoryLogger(string categoryName, ILogService logService, LogLevel minimumLevel)
    {
        _categoryName = categoryName.Contains('.', StringComparison.Ordinal)
            ? categoryName[(categoryName.LastIndexOf('.') + 1)..]
            : categoryName;

        _logService = logService;
        _minimumLevel = minimumLevel;
    }

    /// <inheritdoc />
    public IDisposable? BeginScope<TState>(TState state) where TState : notnull => null;

    /// <inheritdoc />
    public bool IsEnabled(LogLevel logLevel) => logLevel >= _minimumLevel;

    /// <inheritdoc />
    public void Log<TState>(
        LogLevel logLevel,
        EventId eventId,
        TState state,
        Exception? exception,
        Func<TState, Exception?, string> formatter)
    {
        if (!IsEnabled(logLevel))
        {
            return;
        }

        string message = formatter(state, exception);
        string level = logLevel switch
        {
            LogLevel.Trace => "TRC",
            LogLevel.Debug => "DBG",
            LogLevel.Information => "INF",
            LogLevel.Warning => "WRN",
            LogLevel.Error => "ERR",
            LogLevel.Critical => "CRT",
            _ => "UNK"
        };

        _logService.Log(level, $"[{_categoryName}] {message}", exception);
    }
}