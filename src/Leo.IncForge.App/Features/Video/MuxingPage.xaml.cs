using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Video;

/// <summary>
/// Страница инструмента «Муксинг».
/// Объединение медиапотоков в единый контейнер.
/// </summary>
public sealed partial class MuxingPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public MuxingViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="MuxingPage"/>.
    /// </summary>
    public MuxingPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<MuxingViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
