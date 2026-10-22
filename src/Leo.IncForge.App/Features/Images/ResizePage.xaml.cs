using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Images;

/// <summary>
/// Страница инструмента «Ресайз».
/// Масштабирование и обрезка изображений.
/// </summary>
public sealed partial class ResizePage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public ResizeViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="ResizePage"/>.
    /// </summary>
    public ResizePage()
    {
        ViewModel = App.Current.Services.GetRequiredService<ResizeViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
