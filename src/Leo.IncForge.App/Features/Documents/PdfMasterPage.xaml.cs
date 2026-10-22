using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Documents;

/// <summary>
/// Страница инструмента «PDF мастер».
/// Объединение, разделение и обработка PDF-документов.
/// </summary>
public sealed partial class PdfMasterPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public PdfMasterViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="PdfMasterPage"/>.
    /// </summary>
    public PdfMasterPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<PdfMasterViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
