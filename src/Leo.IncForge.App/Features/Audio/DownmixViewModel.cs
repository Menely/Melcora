namespace Leo.IncForge.App.Features.Audio;

/// <summary>
/// ViewModel инструмента «Даунмикс».
/// Управляет состоянием и параметрами даунмикса
/// многоканального аудио через Dolby Encoding Engine.
/// </summary>
public partial class DownmixViewModel : ViewModelBase
{
    /// <summary>
    /// Путь к выбранному исходному файлу.
    /// </summary>
    [ObservableProperty]
    private string _inputFilePath = string.Empty;

    /// <summary>
    /// Текущий статус выполнения операции.
    /// </summary>
    [ObservableProperty]
    private string _statusText = "Ожидание запуска...";
}
