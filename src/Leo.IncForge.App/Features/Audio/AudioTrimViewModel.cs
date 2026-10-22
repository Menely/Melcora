namespace Leo.IncForge.App.Features.Audio;

/// <summary>
/// ViewModel инструмента «Нарезка аудио».
/// Управляет состоянием и параметрами обрезки
/// аудиофайлов по временным меткам.
/// </summary>
public partial class AudioTrimViewModel : ViewModelBase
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
