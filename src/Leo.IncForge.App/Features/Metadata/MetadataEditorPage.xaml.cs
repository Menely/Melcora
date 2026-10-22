using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Metadata;

/// <summary>
/// Страница инструмента «Редактор метаданных».
/// Добавление и редактирование тегов, обложек, описаний.
/// </summary>
public sealed partial class MetadataEditorPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public MetadataEditorViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="MetadataEditorPage"/>.
    /// </summary>
    public MetadataEditorPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<MetadataEditorViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
