namespace Leo.IncForge.Core.Abstractions;

using System;

/// <summary>
/// Представляет отдельное сообщение журнала (лога).
/// </summary>
public class LogMessage
{
    /// <summary>
    /// Время формирования сообщения.
    /// </summary>
    public DateTime Timestamp { get; set; }

    /// <summary>
    /// Время в формате, пригодном для отображения в интерфейсе.
    /// </summary>
    public string FormattedTimestamp => Timestamp.ToString("HH:mm:ss");

    /// <summary>
    /// Уровень сообщения: TRC, DBG, INF, WRN, ERR, CRT.
    /// </summary>
    public string Level { get; set; } = string.Empty;

    /// <summary>
    /// Текст сообщения.
    /// </summary>
    public string Message { get; set; } = string.Empty;

    /// <summary>
    /// Представление связанного исключения (пустая строка, если исключения нет).
    /// </summary>
    public string ExceptionInfo { get; set; } = string.Empty;
}

/// <summary>
/// Интерфейс сервиса логирования, предоставляющего доступ к потоку журнала
/// в реальном времени.
/// </summary>
public interface ILogService
{
    /// <summary>
    /// Событие, возникающее при получении новой записи журнала.
    /// </summary>
    event Action<LogMessage>? LogReceived;

    /// <summary>
    /// Добавляет новое сообщение в журнал.
    /// </summary>
    /// <param name="level">Уровень сообщения.</param>
    /// <param name="message">Текст сообщения.</param>
    /// <param name="exception">Связанное исключение, если применимо.</param>
    void Log(string level, string message, Exception? exception = null);
}