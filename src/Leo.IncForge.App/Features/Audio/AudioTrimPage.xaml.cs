using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Audio;

/// <summary>
/// Страница инструмента «Нарезка аудио».
/// Обрезка аудиофайлов по временным меткам.
/// </summary>
public sealed partial class AudioTrimPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public AudioTrimViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="AudioTrimPage"/>.
    /// </summary>
    public AudioTrimPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<AudioTrimViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
