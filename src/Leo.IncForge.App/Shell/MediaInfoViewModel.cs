using System;
using System.Threading.Tasks;

using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Models;

using Microsoft.Extensions.Logging;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// ViewModel для окна глубокого анализа медиафайлов MediaInfo.
/// </summary>
public partial class MediaInfoViewModel : ViewModelBase
{
    private readonly IMediaInfoService _mediaInfoService;
    private readonly ILogger<MediaInfoViewModel> _logger;

    [ObservableProperty]
    private bool _isLoading = true;

    [ObservableProperty]
    private string _statusMessage = "Загрузка и анализ медиафайла...";

    [ObservableProperty]
    private MediaInfoDetails? _details;

    /// <summary>
    /// Инициализирует новый экземпляр класса <see cref="MediaInfoViewModel"/>.
    /// </summary>
    public MediaInfoViewModel(
        IMediaInfoService mediaInfoService,
        ILogger<MediaInfoViewModel> logger)
    {
        _mediaInfoService = mediaInfoService;
        _logger = logger;
    }

    /// <summary>
    /// Выполняет асинхронный анализ файла и заполняет модель отчёта.
    /// </summary>
    /// <param name="filePath">Путь к исследуемому файлу.</param>
    public async Task LoadMediaInfoAsync(string filePath)
    {
        IsLoading = true;
        StatusMessage = "Выполняется ffprobe анализ медиапотоков...";

        try
        {
            Details = await _mediaInfoService.AnalyzeAsync(filePath);
            IsLoading = false;
        }
        catch (Exception ex)
        {
            _logger.LogError(ex, "Ошибка при загрузке MediaInfo для файла: {Path}", filePath);
            StatusMessage = $"Ошибка анализа: {ex.Message}";
            IsLoading = false;
        }
    }

    /// <summary>
    /// Копирует подробный текстовый отчёт в системный буфер обмена.
    /// </summary>
    [RelayCommand]
    private void CopyReportToClipboard()
    {
        if (Details == null || string.IsNullOrWhiteSpace(Details.FormattedTextReport))
        {
            return;
        }

        var dataPackage = new Windows.ApplicationModel.DataTransfer.DataPackage();
        dataPackage.SetText(Details.FormattedTextReport);
        Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(dataPackage);
    }
}
