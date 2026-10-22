namespace Leo.IncForge.App.Features.Images;

/// <summary>
/// ViewModel инструмента «Ресайз».
/// Управляет состоянием и параметрами масштабирования
/// и обрезки изображений.
/// </summary>
public partial class ResizeViewModel : ViewModelBase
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
