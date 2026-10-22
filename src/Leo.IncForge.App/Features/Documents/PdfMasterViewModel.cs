namespace Leo.IncForge.App.Features.Documents;

/// <summary>
/// ViewModel инструмента «PDF мастер».
/// Управляет состоянием и параметрами объединения,
/// разделения и обработки PDF-документов.
/// </summary>
public partial class PdfMasterViewModel : ViewModelBase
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
