using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Images;

/// <summary>
/// Страница инструмента «Удаление полос».
/// Дебандинг градиентных артефактов на изображениях.
/// </summary>
public sealed partial class DebandPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public DebandViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="DebandPage"/>.
    /// </summary>
    public DebandPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<DebandViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
