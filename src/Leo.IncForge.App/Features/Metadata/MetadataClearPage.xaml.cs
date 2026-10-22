using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Metadata;

/// <summary>
/// Страница инструмента «Очистка метаданных».
/// Полное удаление всех тегов и метаинформации из файлов.
/// </summary>
public sealed partial class MetadataClearPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public MetadataClearViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="MetadataClearPage"/>.
    /// </summary>
    public MetadataClearPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<MetadataClearViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
