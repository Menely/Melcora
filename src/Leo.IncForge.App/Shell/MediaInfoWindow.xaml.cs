using System;
using System.Threading.Tasks;

using Leo.IncForge.App.Services;
using Leo.IncForge.Core.Models;

using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// Окно глубокого анализа параметров медиаконтейнера и медиапотоков MediaInfo.
/// </summary>
public sealed partial class MediaInfoWindow : Window
{
    /// <summary>
    /// ViewModel текущего окна анализа.
    /// </summary>
    public MediaInfoViewModel ViewModel { get; }

    /// <summary>
    /// Заголовок окна с названием программы из настроек.
    /// </summary>
    public string AppTitle { get; }

    /// <summary>
    /// Инициализирует новый экземпляр класса <see cref="MediaInfoWindow"/>.
    /// </summary>
    public MediaInfoWindow()
    {
        InitializeComponent();
        ViewModel = App.Current.Services.GetRequiredService<MediaInfoViewModel>();

        ISettingsService settings = App.Current.Services.GetRequiredService<ISettingsService>();
        AppTitle = $"{settings.AppName} — сведения MediaInfo";
        Title = AppTitle;

        ConfigureWindowAppearance();
    }

    /// <summary>
    /// Настраивает внешний вид окна: применяет выбранный пользователем
    /// материал подложки и тему оформления.
    /// </summary>
    private void ConfigureWindowAppearance()
    {
        App.Current.ApplyAppearanceToWindow(this);
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);

        AppWindow.Resize(new Windows.Graphics.SizeInt32(850, 620));
    }

    /// <summary>
    /// Загружает отчёт о файле и отображает результат в интерфейсе.
    /// </summary>
    /// <param name="filePath">Путь к анализируемому файлу.</param>
    public async Task AnalyzeFileAsync(string filePath)
    {
        await ViewModel.LoadMediaInfoAsync(filePath);

        LoadingPanel.Visibility = Visibility.Collapsed;
        MainContentGrid.Visibility = Visibility.Visible;

        MediaInfoDetails? details = ViewModel.Details;
        if (details != null)
        {
            FileNameTextBlock.Text = details.FileName;
            FileSizeTextBlock.Text = details.FileSizeFormatted;
            DurationTextBlock.Text = details.DurationFormatted;
            OverallBitrateTextBlock.Text = details.OverallBitrateFormatted;

            VideoItemsControl.ItemsSource = details.VideoStreams;
            AudioItemsControl.ItemsSource = details.AudioStreams;
            SubtitleItemsControl.ItemsSource = details.SubtitleStreams;
            RawJsonTextBox.Text = details.RawJsonReport;
        }
        else
        {
            StatusTextBlock.Text = ViewModel.StatusMessage;
            LoadingPanel.Visibility = Visibility.Visible;
        }
    }

    private void CopyReportButton_Click(object sender, RoutedEventArgs e)
    {
        ViewModel.CopyReportToClipboardCommand.Execute(null);
    }
}
