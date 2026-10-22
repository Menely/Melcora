using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Video;

/// <summary>
/// Страница инструмента «Транскодер».
/// Перекодирование видеопотоков (H.264, HEVC, AV1).
/// </summary>
public sealed partial class TranscoderPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public TranscoderViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="TranscoderPage"/>.
    /// </summary>
    public TranscoderPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<TranscoderViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
