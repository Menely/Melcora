namespace Leo.IncForge.App.Features.Video;

/// <summary>
/// ViewModel инструмента «Транскодер».
/// Управляет состоянием и параметрами перекодирования
/// видеопотоков (H.264, HEVC, AV1).
/// </summary>
public partial class TranscoderViewModel : ViewModelBase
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
