namespace Leo.IncForge.App.Features.Metadata;

/// <summary>
/// ViewModel инструмента «Очистка метаданных».
/// Управляет состоянием и параметрами полного
/// удаления всех тегов и метаинформации из файлов.
/// </summary>
public partial class MetadataClearViewModel : ViewModelBase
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
