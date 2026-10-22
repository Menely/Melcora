using System;

using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Microsoft.UI.Xaml.Controls;


namespace Leo.IncForge.App.Features.Downloader;

/// <summary>
/// Страница инструмента «Загрузчик».
/// Позволяет скачивать видео и аудио из интернета через yt-dlp.
/// </summary>
public sealed partial class DownloaderPage : Page
{
    private readonly ILogger<DownloaderPage>? _logger;

    /// <summary>
    /// ViewModel страницы загрузчика.
    /// </summary>
    public DownloaderViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="DownloaderPage"/>.
    /// </summary>
    public DownloaderPage()
    {
        _logger = App.Current.Services.GetService<ILogger<DownloaderPage>>();
        ViewModel = App.Current.Services.GetRequiredService<DownloaderViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }

    /// <summary>
    /// Обрабатывает нажатие кнопки вставки URL из буфера обмена.
    /// </summary>
    private async void PasteButton_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        try
        {
            Windows.ApplicationModel.DataTransfer.DataPackageView dataPackageView =
                Windows.ApplicationModel.DataTransfer.Clipboard.GetContent();

            if (dataPackageView.Contains(Windows.ApplicationModel.DataTransfer.StandardDataFormats.Text))
            {
                string text = await dataPackageView.GetTextAsync();
                ViewModel.Url = text.Trim();
            }
        }
        catch (Exception ex)
        {
            _logger?.LogWarning(ex, "Ошибка при чтении буфера обмена.");
        }
    }
}
