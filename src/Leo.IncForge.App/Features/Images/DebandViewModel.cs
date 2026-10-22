namespace Leo.IncForge.App.Features.Images;

/// <summary>
/// ViewModel инструмента «Удаление полос».
/// Управляет состоянием и параметрами дебандинга
/// градиентных артефактов на изображениях.
/// </summary>
public partial class DebandViewModel : ViewModelBase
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
