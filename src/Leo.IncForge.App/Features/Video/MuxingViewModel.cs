namespace Leo.IncForge.App.Features.Video;

/// <summary>
/// ViewModel инструмента «Муксинг».
/// Управляет состоянием и параметрами объединения
/// медиапотоков в единый контейнер.
/// </summary>
public partial class MuxingViewModel : ViewModelBase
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
