namespace Leo.IncForge.App.Features.Metadata;

/// <summary>
/// ViewModel инструмента «Редактор метаданных».
/// Управляет состоянием и параметрами добавления
/// и редактирования тегов, обложек и описаний.
/// </summary>
public partial class MetadataEditorViewModel : ViewModelBase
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
