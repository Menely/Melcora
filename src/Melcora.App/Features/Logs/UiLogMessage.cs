namespace Melcora.App.Features.Logs;

/// <summary>
/// Представляет сообщение лога, отформатированное и расцвеченное для отображения в пользовательском интерфейсе.
/// </summary>
public sealed class UiLogMessage
{
    /// <summary>
    /// Отформатированная метка времени сообщения.
    /// </summary>
    public string FormattedTimestamp { get; set; } = string.Empty;

    /// <summary>
    /// Уровень важности сообщения (INF, WRN, ERR и др.).
    /// </summary>
    public string Level { get; set; } = string.Empty;

    /// <summary>
    /// Текст сообщения.
    /// </summary>
    public string Message { get; set; } = string.Empty;

    /// <summary>
    /// Сведения об исключении (стек вызовов), если имеются.
    /// </summary>
    public string ExceptionInfo { get; set; } = string.Empty;

    /// <summary>
    /// Цвет уровня важности в шестнадцатеричном формате.
    /// </summary>
    public string LevelColor { get; set; } = "#F8F8F2";

    /// <summary>
    /// Цвет текста сообщения.
    /// </summary>
    public string MsgColor { get; set; } = "#F8F8F2";

    /// <summary>
    /// Состояние видимости блока сведений об исключении.
    /// </summary>
    public string ExceptionVisibility { get; set; } = "Collapsed";
}
