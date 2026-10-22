using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Audio;

/// <summary>
/// Страница инструмента «Даунмикс».
/// Даунмикс многоканального аудио через Dolby Encoding Engine.
/// </summary>
public sealed partial class DownmixPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public DownmixViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="DownmixPage"/>.
    /// </summary>
    public DownmixPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<DownmixViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
