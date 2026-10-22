using CommunityToolkit.Mvvm.Input;
using Leo.IncForge.App.Services;
using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Models;
using System.Collections.ObjectModel;
using Microsoft.Extensions.Logging;

namespace Leo.IncForge.App.Features.Downloader;

/// <summary>
/// ViewModel инструмента «Загрузчик».
/// Управляет состоянием и параметрами загрузки медиаконтента из интернета
/// с отображением прогресса в реальном времени.
/// </summary>
public partial class DownloaderViewModel : ViewModelBase
{
    private readonly IYtdlpService _ytdlpService;
    private readonly NetrcFile _netrcFile;
    private readonly ISettingsService _settingsService;
    private readonly IAuthStorageService _authStorageService;
    private readonly ITaskbarProgressService? _taskbarProgressService;
    private readonly ILogger<DownloaderViewModel>? _logger;
    private readonly Microsoft.UI.Dispatching.DispatcherQueue _dispatcherQueue;
    private CancellationTokenSource? _cancellationTokenSource;

    /// <summary>
    /// Максимальное количество строк в журнале загрузки.
    /// </summary>
    private const int MaxLogLines = 500;

    private static readonly string[] BrowserNames =
    [
        "chrome", "edge", "firefox", "opera", "safari", "vivaldi"
    ];

    /// <summary>
    /// Возвращает идентификатор браузера для чтения cookies.
    /// </summary>
    private string ResolveBrowserName()
        => (uint)SelectedBrowserIndex < (uint)BrowserNames.Length
            ? BrowserNames[SelectedBrowserIndex]
            : BrowserNames[0];

    partial void OnUrlChanged(string value)
    {
        IsVideoInfoVisible = false;
        VideoFormats.Clear();
        AudioFormats.Clear();
        SubtitleFormats.Clear();

        // Ранее выбранные форматы относились к предыдущей ссылке:
        // после анализа нового адреса они подставлялись к ролику,
        // у которого таких форматов нет.
        SelectedVideoFormat = null;
        SelectedAudioFormat = null;
        SelectedSubtitleFormat = null;
    }

    /// <summary>
    /// URL для загрузки.
    /// </summary>
    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(StartDownloadCommand))]
    private string _url = string.Empty;

    /// <summary>
    /// Директория сохранения загруженных файлов.
    /// </summary>
    [ObservableProperty]
    private string _targetDirectory = string.Empty;

    /// <summary>
    /// Тип загрузки: 0 = Видео + Аудио, 1 = Только Аудио, 2 = Видео + сабы.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(VideoSettingsVisibility))]
    [NotifyPropertyChangedFor(nameof(AudioSettingsVisibility))]
    [NotifyPropertyChangedFor(nameof(VideoWithSubsSettingsVisibility))]
    private int _downloadTypeIndex;

    /// <summary>
    /// Запаковывать ли субтитры и видео в MKV (доступно при DownloadTypeIndex == 2).
    /// </summary>
    [ObservableProperty]
    private bool _packSubsIntoMkv = true;

    /// <summary>
    /// Индекс выбранной вкладки в правой панели (0 = Статистика, 1 = Журнал).
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(StatsVisibility))]
    [NotifyPropertyChangedFor(nameof(LogsVisibility))]
    private int _infoPaneSelectedIndex = 0;

    /// <summary>
    /// Индекс качества видео: 0=Лучшее, 1=1080p, 2=720p, 3=480p, 4=360p.
    /// </summary>
    [ObservableProperty]
    private int _qualityIndex;

    /// <summary>
    /// Индекс аудиоформата при режиме "Только Аудио": 0=MP3, 1=M4A, 2=FLAC.
    /// </summary>
    [ObservableProperty]
    private int _audioFormatIndex;

    /// <summary>
    /// Использовать ли куки из браузера.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(BrowserSelectionVisibility))]
    private bool _useBrowserCookies;

    /// <summary>
    /// Индекс выбранного браузера для импорта куки: 0=Chrome, 1=Edge, 2=Firefox, 3=Opera, 4=Safari, 5=Vivalди.
    /// </summary>
    [ObservableProperty]
    private int _selectedBrowserIndex;

    /// <summary>
    /// Встраивать ли обложки и метаданные в скачанный файл.
    /// </summary>
    [ObservableProperty]
    private bool _embedMetadata;

    /// <summary>
    /// Коллекция сохраненных шаблонов авторизации.
    /// </summary>
    public ObservableCollection<AuthPreset> AuthPresets { get; } = new();

    /// <summary>
    /// Индекс выбранного шаблона авторизации.
    /// </summary>
    [ObservableProperty]
    private int _selectedAuthPresetIndex = -1;

    /// <summary>
    /// URL для нового шаблона.
    /// </summary>
    [ObservableProperty]
    private string _newAuthUrl = string.Empty;

    /// <summary>
    /// Название для нового шаблона.
    /// </summary>
    [ObservableProperty]
    private string _newAuthName = string.Empty;

    /// <summary>
    /// Логин для нового шаблона.
    /// </summary>
    [ObservableProperty]
    private string _newAuthLogin = string.Empty;

    /// <summary>
    /// Пароль для нового шаблона.
    /// </summary>
    [ObservableProperty]
    private string _newAuthPassword = string.Empty;

    /// <summary>
    /// Включена ли авторизация (показывает/скрывает поля).
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(AuthFieldsVisibility))]
    private bool _isAuthEnabled;

    /// <summary>
    /// Процент выполнения загрузки (0.0 - 100.0).
    /// </summary>
    [ObservableProperty]
    private double _progressValue;

    /// <summary>
    /// Текст текущей скорости загрузки (например, "4.5 МБ/с").
    /// </summary>
    [ObservableProperty]
    private string _speedText = "--";

    /// <summary>
    /// Текст оставшегося времени (например, "00:12").
    /// </summary>
    [ObservableProperty]
    private string _etaText = "--";

    /// <summary>
    /// Текущий статус операции.
    /// </summary>
    [ObservableProperty]
    private string _statusText = "Ожидание запуска";


    /// <summary>
    /// Текст для прогресс бара (например "45%").
    /// </summary>
    [ObservableProperty]
    private string _progressText = "";

    private string _downloadSizeProgressText = "--";

    /// <summary>
    /// Текст с объёмом скачивания.
    /// </summary>
    public string DownloadSizeProgressText
    {
        get
        {
            if (IsDownloading)
            {
                return _downloadSizeProgressText;
            }
            return TotalExpectedSize;
        }
        set => SetProperty(ref _downloadSizeProgressText, value);
    }

    /// <summary>
    /// Идет ли процесс анализа видео.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(AnalyzingVisibility))]
    [NotifyPropertyChangedFor(nameof(NoVideoVisibility))]
    private bool _isAnalyzing;

    /// <summary>
    /// Название видео.
    /// </summary>
    [ObservableProperty]
    private string _videoTitle = string.Empty;

    /// <summary>
    /// Название канала.
    /// </summary>
    [ObservableProperty]
    private string _channelName = string.Empty;

    /// <summary>
    /// Количество просмотров.
    /// </summary>
    [ObservableProperty]
    private string _viewCount = string.Empty;

    /// <summary>
    /// Длительность видео.
    /// </summary>
    [ObservableProperty]
    private string _duration = string.Empty;

    /// <summary>
    /// Ссылка на обложку видео.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ThumbnailUri))]
    private string _thumbnailUrl = string.Empty;

    public System.Uri? ThumbnailUri
    {
        get
        {
            if (string.IsNullOrWhiteSpace(ThumbnailUrl)) return null;
            if (System.Uri.TryCreate(ThumbnailUrl, System.UriKind.Absolute, out var uri)) return uri;
            return null;
        }
    }

    /// <summary>
    /// Показывать ли блок с информацией о видео.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(VideoInfoVisibility))]
    [NotifyPropertyChangedFor(nameof(NoVideoVisibility))]
    [NotifyPropertyChangedFor(nameof(AnalyzeButtonVisibility))]
    [NotifyPropertyChangedFor(nameof(StartButtonVisibility))]
    private bool _isVideoInfoVisible;

    public Microsoft.UI.Xaml.Visibility AnalyzingVisibility
        => IsAnalyzing ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    public Microsoft.UI.Xaml.Visibility VideoInfoVisibility
        => IsVideoInfoVisible ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    public Microsoft.UI.Xaml.Visibility NoVideoVisibility
        => !IsVideoInfoVisible ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Коллекция доступных форматов для отображения в таблице (сгруппированные).
    /// </summary>
    public ObservableCollection<VideoFormatGroup> AvailableFormats { get; } = new();

    /// <summary>
    /// Список доступных видеоформатов.
    /// </summary>
    [ObservableProperty]
    private ObservableCollection<VideoFormatGroup> _videoFormats = new();

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(AudioFormatsVisibility))]
    private ObservableCollection<VideoFormatGroup> _audioFormats = new();

    public Visibility AudioFormatsVisibility => AudioFormats.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    /// <summary>
    /// Определяет видимость секции видеоформатов в зависимости от выбранного режима загрузки.
    /// Видео скрывается в режиме "Только Аудио" (DownloadTypeIndex == 1).
    /// </summary>
    public Visibility VideoFormatsVisibility 
        => (DownloadTypeIndex != 1 && VideoFormats.Count > 0) 
            ? Visibility.Visible 
            : Visibility.Collapsed;

    /// <summary>
    /// Определяет видимость разделителя между секциями видео и аудио.
    /// Разделитель отображается, только если видны обе секции одновременно.
    /// </summary>
    public Visibility VideoAudioSeparatorVisibility 
        => (VideoFormatsVisibility == Visibility.Visible && AudioFormatsVisibility == Visibility.Visible)
            ? Visibility.Visible 
            : Visibility.Collapsed;

    private int ParseQualityForSort(string quality)
    {
        if (string.IsNullOrWhiteSpace(quality)) return 0;
        System.Text.RegularExpressions.Match match = System.Text.RegularExpressions.Regex.Match(quality, @"(\d+)p?");
        if (match.Success && int.TryParse(match.Groups[1].Value, out int q))
            return q;
        return 0;
    }

    /// <summary>
    /// Определяет текстовую метку качества видео (например, "1080p") на основе метаданных формата.
    /// Сначала проверяет примечание формата (Note). Если оно не содержит валидного обозначения,
    /// пытается извлечь высоту кадра из разрешения (Resolution).
    /// </summary>
    /// <param name="format">Объект формата видео, для которого определяется метка.</param>
    /// <returns>Строка с обозначением качества (например, "1080p") или "Unknown", если определить не удалось.</returns>
    private string GetVideoQualityLabel(VideoFormat format)
    {
        if (format == null)
        {
            return "Unknown";
        }

        // 1. Проверяем Note (примечание формата), так как yt-dlp часто пишет туда "1080p", "1080p60" и т.д.
        if (!string.IsNullOrWhiteSpace(format.Note))
        {
            // Проверка на точное соответствие формату вида "1080p" или "1080p60"
            System.Text.RegularExpressions.Match matchNote = System.Text.RegularExpressions.Regex.Match(format.Note, @"^\d+p\d*$");
            if (matchNote.Success)
            {
                return format.Note;
            }

            // Проверка на наличие подстроки вида "1080p" в начале
            System.Text.RegularExpressions.Match matchSimple = System.Text.RegularExpressions.Regex.Match(format.Note, @"^(\d+)p");
            if (matchSimple.Success)
            {
                return matchSimple.Value;
            }
        }

        // 2. Если Note пуст или не содержит качества, пробуем распарсить Resolution (например, "1920x1080")
        if (!string.IsNullOrWhiteSpace(format.Resolution) && format.Resolution.Contains('x'))
        {
            string[] parts = format.Resolution.Split('x');
            if (parts.Length == 2 && int.TryParse(parts[1], out int height))
            {
                return $"{height}p";
            }
        }

        // 3. Если не удалось распарсить разрешение, но Note не пуст — возвращаем Note
        if (!string.IsNullOrWhiteSpace(format.Note))
        {
            return format.Note;
        }

        return "Unknown";
    }


    private void FilterFormats()
    {
        // В текущей реализации мы уже заполнили 3 коллекции независимо.
        // DownloadTypeIndex определяет, какие из них используются для загрузки,
        // но UI (xaml) показывает/скрывает нужные списки через Visibility (например, VideoWithSubsSettingsVisibility)
        // Поэтому здесь можно ничего не делать, либо вызывать PropertyChanged для Visibility свойств.
        OnPropertyChanged(nameof(AudioFormatsVisibility));
        OnPropertyChanged(nameof(VideoWithSubsSettingsVisibility));
        OnPropertyChanged(nameof(SubtitleFormatsVisibility));
        OnPropertyChanged(nameof(VideoFormatsVisibility));
        OnPropertyChanged(nameof(VideoAudioSeparatorVisibility));
    }

    /// <summary>
    /// Список доступных субтитров.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(SubtitleFormatsVisibility))]
    private ObservableCollection<SubtitleFormatGroup> _subtitleFormats = new();

    public Visibility SubtitleFormatsVisibility => (DownloadTypeIndex == 2 && SubtitleFormats.Count > 0) ? Visibility.Visible : Visibility.Collapsed;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(TotalExpectedSize))]
    [NotifyPropertyChangedFor(nameof(DownloadSizeProgressText))]
    private VideoFormatGroup? _selectedVideoFormat;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(TotalExpectedSize))]
    [NotifyPropertyChangedFor(nameof(DownloadSizeProgressText))]
    private VideoFormatGroup? _selectedAudioFormat;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(TotalExpectedSize))]
    [NotifyPropertyChangedFor(nameof(DownloadSizeProgressText))]
    private SubtitleFormatGroup? _selectedSubtitleFormat;

    public string TotalExpectedSize
    {
        get
        {
            double totalMb = 0;
            
            double ParseSize(string? sizeStr)
            {
                if (string.IsNullOrWhiteSpace(sizeStr) || sizeStr == "Unknown") return 0;
                System.Text.RegularExpressions.Match match = System.Text.RegularExpressions.Regex.Match(sizeStr, @"[\d.,]+");
                if (match.Success && double.TryParse(match.Value.Replace(',', '.'), System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out double val))
                {
                    if (sizeStr.Contains("GB", StringComparison.OrdinalIgnoreCase)) return val * 1024;
                    if (sizeStr.Contains("KB", StringComparison.OrdinalIgnoreCase)) return val / 1024;
                    return val; // MB default
                }
                return 0;
            }

            if (SelectedVideoFormat?.SelectedFormat != null) totalMb += ParseSize(SelectedVideoFormat.SelectedFormat.FileSize);
            if (SelectedAudioFormat?.SelectedFormat != null) totalMb += ParseSize(SelectedAudioFormat.SelectedFormat.FileSize);
            
            // Сабы весят мало, но если бы размер был известен, добавили бы
            if (totalMb == 0) return "Неизвестно";
            
            return totalMb >= 1024 ? $"~{totalMb / 1024:F2} GB" : $"~{totalMb:F2} MB";
        }
    }

    /// <summary>
    /// Выбранная группа форматов.
    /// </summary>
    [ObservableProperty]
    private VideoFormatGroup? _selectedFormatGroup;
    
    // Внутреннее хранилище всех форматов
    private IReadOnlyList<VideoFormat> _allFormats = Array.Empty<VideoFormat>();

    /// <summary>
    /// Флаг, указывающий, выполняется ли загрузка в данный момент.
    /// </summary>
    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(StartDownloadCommand))]
    [NotifyCanExecuteChangedFor(nameof(CancelDownloadCommand))]
    [NotifyPropertyChangedFor(nameof(AnalyzeButtonVisibility))]
    [NotifyPropertyChangedFor(nameof(StartButtonVisibility))]
    [NotifyPropertyChangedFor(nameof(CancelButtonVisibility))]
    private bool _isDownloading;

    /// <summary>
    /// Журнал вывода процесса yt-dlp для отображения в UI.
    /// </summary>
    public System.Collections.ObjectModel.ObservableCollection<string> LogLines { get; } = new();

    /// <summary>
    /// Видимость кнопки "Анализировать".
    /// </summary>
    public Microsoft.UI.Xaml.Visibility AnalyzeButtonVisibility
        => !IsDownloading && !IsVideoInfoVisible ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость кнопки "Скачать".
    /// </summary>
    public Microsoft.UI.Xaml.Visibility StartButtonVisibility
        => !IsDownloading && IsVideoInfoVisible ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость кнопки "Отмена".
    /// </summary>
    public Microsoft.UI.Xaml.Visibility CancelButtonVisibility
        => IsDownloading ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость панели настроек качества видео.
    /// </summary>
    public Microsoft.UI.Xaml.Visibility VideoSettingsVisibility
        => (DownloadTypeIndex == 0 || DownloadTypeIndex == 2)
            ? Microsoft.UI.Xaml.Visibility.Visible
            : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость панели выбора аудиоформата.
    /// </summary>
    public Microsoft.UI.Xaml.Visibility AudioSettingsVisibility
        => DownloadTypeIndex == 1
            ? Microsoft.UI.Xaml.Visibility.Visible
            : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость настроек для субтитров и MKV.
    /// </summary>
    public Microsoft.UI.Xaml.Visibility VideoWithSubsSettingsVisibility
        => DownloadTypeIndex == 2
            ? Microsoft.UI.Xaml.Visibility.Visible
            : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость панели "Статистика" в зависимости от выбранного SegmentedItem.
    /// </summary>
    public Microsoft.UI.Xaml.Visibility StatsVisibility
        => InfoPaneSelectedIndex == 0
            ? Microsoft.UI.Xaml.Visibility.Visible
            : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость панели "Журнал" в зависимости от выбранного SegmentedItem.
    /// </summary>
    public Microsoft.UI.Xaml.Visibility LogsVisibility
        => InfoPaneSelectedIndex == 1
            ? Microsoft.UI.Xaml.Visibility.Visible
            : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость выбора браузера для куки.
    /// </summary>
    public Microsoft.UI.Xaml.Visibility BrowserSelectionVisibility
        => UseBrowserCookies
            ? Microsoft.UI.Xaml.Visibility.Visible
            : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Видимость полей авторизации в зависимости от тумблера.
    /// </summary>
    public Microsoft.UI.Xaml.Visibility AuthFieldsVisibility
        => IsAuthEnabled
            ? Microsoft.UI.Xaml.Visibility.Visible
            : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Инициализирует экземпляр <see cref="DownloaderViewModel"/> с внедрёнными зависимостями.
    /// </summary>
    public DownloaderViewModel(
        IYtdlpService ytdlpService,
        NetrcFile netrcFile,
        ISettingsService settingsService,
        IAuthStorageService authStorageService,
        ITaskbarProgressService? taskbarProgressService = null,
        ILogger<DownloaderViewModel>? logger = null)
    {
        _ytdlpService = ytdlpService;
        _netrcFile = netrcFile;
        _settingsService = settingsService;
        _authStorageService = authStorageService;
        _taskbarProgressService = taskbarProgressService;
        _logger = logger;
        _dispatcherQueue = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread();

        // Восстанавливаем настройки из сервиса
        _downloadTypeIndex = _settingsService.DownloadTypeIndex;
        _qualityIndex = _settingsService.DownloadQualityIndex;
        _audioFormatIndex = _settingsService.DownloadAudioFormatIndex;
        _useBrowserCookies = _settingsService.UseBrowserCookies;
        _selectedBrowserIndex = _settingsService.SelectedBrowserIndex;
        _embedMetadata = _settingsService.EmbedMetadata;
        _isAuthEnabled = _settingsService.IsAuthEnabled;

        if (_authStorageService.AuthPresets != null)
        {
            foreach (var preset in _authStorageService.AuthPresets)
            {
                AuthPresets.Add(preset);
            }
        }
        _selectedAuthPresetIndex = _authStorageService.SelectedAuthPresetIndex;
    }

    partial void OnDownloadTypeIndexChanged(int value)
    {
        _settingsService.DownloadTypeIndex = value;
        _settingsService.Save();
        FilterFormats();
        
        if (value == 2)
        {
            PrioritizeRussianFormats();
        }
    }

    partial void OnQualityIndexChanged(int value)
    {
        _settingsService.DownloadQualityIndex = value;
        _settingsService.Save();
    }

    partial void OnAudioFormatIndexChanged(int value)
    {
        _settingsService.DownloadAudioFormatIndex = value;
        _settingsService.Save();
    }

    partial void OnUseBrowserCookiesChanged(bool value)
    {
        _settingsService.UseBrowserCookies = value;
        _settingsService.Save();
    }

    partial void OnSelectedBrowserIndexChanged(int value)
    {
        _settingsService.SelectedBrowserIndex = value;
        _settingsService.Save();
    }

    partial void OnEmbedMetadataChanged(bool value)
    {
        _settingsService.EmbedMetadata = value;
        _settingsService.Save();
    }

    /// <summary>
    /// Команда выбора директории сохранения через системный диалог.
    /// </summary>
    [RelayCommand]
    private async Task ChooseDirectoryAsync()
    {
        Windows.Storage.Pickers.FolderPicker folderPicker = new()
        {
            SuggestedStartLocation = Windows.Storage.Pickers.PickerLocationId.Downloads
        };
        folderPicker.FileTypeFilter.Add("*");

        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(App.Current.MainWindow);
        WinRT.Interop.InitializeWithWindow.Initialize(folderPicker, hwnd);

        Windows.Storage.StorageFolder? folder = await folderPicker.PickSingleFolderAsync();
        if (folder != null)
        {
            TargetDirectory = folder.Path;
        }
    }

    /// <summary>
    /// Анализирует введенный URL для получения информации и форматов.
    /// </summary>
    [RelayCommand]
    private async Task AnalyzeAsync()
    {
        if (string.IsNullOrWhiteSpace(Url))
        {
            return;
        }

        IsAnalyzing = true;
        IsVideoInfoVisible = false;
        AvailableFormats.Clear();
        VideoFormats.Clear();
        AudioFormats.Clear();
        SubtitleFormats.Clear();
        _allFormats = Array.Empty<VideoFormat>();

        try
        {
            System.Text.StringBuilder extraFlags = new();
            AppendAuthFlags(extraFlags);
            if (UseBrowserCookies)
            {
                extraFlags.Append($" --cookies-from-browser {ResolveBrowserName()}");
            }

            using var analysisCts = new CancellationTokenSource(TimeSpan.FromSeconds(30));
            Leo.IncForge.Core.Models.VideoMetadata metadata = await _ytdlpService.GetVideoInfoAsync(Url, analysisCts.Token, extraFlags.ToString());

            VideoTitle = metadata.Title;
            ChannelName = metadata.Channel;
            Duration = metadata.Duration;
            ViewCount = metadata.ViewCount;
            if (!string.IsNullOrWhiteSpace(metadata.ThumbnailUrl))
            {
                ThumbnailUrl = metadata.ThumbnailUrl;
            }

            _dispatcherQueue.TryEnqueue(() =>
            {
                // Заполняем группы видео
                var videoGroups = metadata.Formats
                    .Where(x => x.VideoCodec != "none")
                    .GroupBy(GetVideoQualityLabel)
                    .Where(g => ParseQualityForSort(g.Key) >= 720)
                    .Select(g => new VideoFormatGroup(g.Key, g.Reverse(), preferM4a: false))
                    .OrderByDescending(g => ParseQualityForSort(g.Quality));
                    
                foreach (var g in videoGroups) VideoFormats.Add(g);

                // Заполняем группы аудио по отдельным звуковым дорожкам
                var audioFormats = metadata.Formats.Where(x => x.VideoCodec == "none" && x.AudioCodec != "none").ToList();
                if (audioFormats.Any())
                {
                    var audioGroups = audioFormats
                        .GroupBy(GetAudioTrackGroupKey)
                        .Select(g => new VideoFormatGroup(GetAudioTrackName(g.First()), g.Reverse(), preferM4a: true))
                        .ToList();

                    // Сортируем: сначала дорожки на русском языке (ru), затем остальные по имени
                    var orderedAudioGroups = audioGroups
                        .OrderByDescending(g => g.Formats.Any(f => NormalizeLanguageCode(f.Language) == "ru"))
                        .ThenBy(g => g.Quality)
                        .ToList();

                    var nameCounts = orderedAudioGroups.GroupBy(g => g.Quality).ToDictionary(g => g.Key, g => g.Count());
                    var nameTracker = new Dictionary<string, int>();

                    foreach (var g in orderedAudioGroups)
                    {
                        if (nameCounts[g.Quality] > 1)
                        {
                            if (!nameTracker.ContainsKey(g.Quality)) nameTracker[g.Quality] = 1;
                            else nameTracker[g.Quality]++;

                            g.Quality = $"{g.Quality} #{nameTracker[g.Quality]}";
                        }
                        AudioFormats.Add(g);
                    }
                }

                // Заполняем группы субтитров только если изначально есть созданные автором русские субтитры
                bool hasRussianSubs = metadata.Subtitles.Any(s => !s.IsAutoGenerated && s.LanguageCode.StartsWith("ru", StringComparison.OrdinalIgnoreCase));
                if (hasRussianSubs)
                {
                    var subGroups = metadata.Subtitles
                        .Where(s => !s.IsAutoGenerated) // Исключаем автоматические субтитры полностью
                        .GroupBy(s => s.LanguageCode)
                        .Select(g => new SubtitleFormatGroup(g.Key, g))
                        .OrderByDescending(g => g.LanguageCode.StartsWith("ru", StringComparison.OrdinalIgnoreCase));
                        
                    foreach (var g in subGroups) SubtitleFormats.Add(g);
                }

                OnPropertyChanged(nameof(AudioFormatsVisibility));
                IsVideoInfoVisible = true;
                FilterFormats();

                // Автоматически выбираем форматы по умолчанию
                if (VideoFormats.Any())
                {
                    SelectedVideoFormat = VideoFormats.First();
                }
                
                if (AudioFormats.Any())
                {
                    SelectedAudioFormat = AudioFormats.First();
                }

                PrioritizeRussianFormats();
            });
        }
        catch (Exception ex)
        {
            _logger?.LogError(ex, "Ошибка при анализе видео. URL: {Url}", Url);
            _dispatcherQueue.TryEnqueue(() =>
            {
                StatusText = "Ошибка анализа: " + ex.Message;
                AvailableFormats.Clear();
            });
        }
        finally
        {
            _dispatcherQueue.TryEnqueue(() => IsAnalyzing = false);
        }
    }


    /// <summary>
    /// Команда запуска скачивания выбранного формата.
    /// </summary>
    [RelayCommand(CanExecute = nameof(CanStartDownload))]
    private async Task StartDownloadAsync()
    {
        LogLines.Clear();
        ProgressValue = 0;
        ProgressText = "0%";
        SpeedText = "--";
        EtaText = "--";
        DownloadSizeProgressText = "--";
        IsDownloading = true;
        StatusText = "Подготовка к загрузке...";

        _cancellationTokenSource = new CancellationTokenSource();

        string outputDir = string.IsNullOrWhiteSpace(TargetDirectory)
            ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads")
            : TargetDirectory;

        string formatSelector;
        if (DownloadTypeIndex == 1)
        {
            formatSelector = SelectedAudioFormat?.SelectedFormat?.FormatId ?? "bestaudio/best";
        }
        else
        {
            string vid = SelectedVideoFormat?.SelectedFormat?.FormatId ?? "bestvideo";
            string aud = SelectedAudioFormat?.SelectedFormat?.FormatId ?? "bestaudio";
            if (SelectedVideoFormat == null && SelectedAudioFormat == null)
            {
                formatSelector = "bestvideo+bestaudio/best";
            }
            else
            {
                formatSelector = $"{vid}+{aud}";
            }
        }
        
        string? audioConvertFormat = DownloadTypeIndex == 1 ? GetAudioFormatString() : null;
        
        // Сборка дополнительных флагов для сервиса
        System.Text.StringBuilder extraFlags = new();
        extraFlags.Append(" --concurrent-fragments 4");
        AppendAuthFlags(extraFlags);

        if (SelectedVideoFormat?.SelectedFormat != null)
        {
            string ext = SelectedVideoFormat.SelectedFormat.Extension;
            if (ext == "mp4" || ext == "webm" || ext == "mkv")
            {
                extraFlags.Append($" --merge-output-format {ext}");
            }
        }
        
        if (DownloadTypeIndex == 2)
        {
            if (SelectedSubtitleFormat != null)
            {
                if (SelectedSubtitleFormat.IsAutoGenerated)
                {
                    extraFlags.Append($" --write-auto-subs --sub-langs {SelectedSubtitleFormat.LanguageCode}");
                }
                else
                {
                    extraFlags.Append($" --write-subs --sub-langs {SelectedSubtitleFormat.LanguageCode}");
                }
            }
            else
            {
                extraFlags.Append(" --write-subs --write-auto-subs --sub-langs all");
            }

            // Конвертируем субтитры в SRT перед упаковкой/сохранением для стабильной поддержки медиаплеерами
            extraFlags.Append(" --convert-subs srt");

            if (PackSubsIntoMkv)
            {
                extraFlags.Append(" --merge-output-format mkv --embed-subs");
            }
        }
        
        if (EmbedMetadata)
        {
            extraFlags.Append(" --embed-metadata --embed-thumbnail --convert-thumbnails jpg --postprocessor-args \"ThumbnailsConvertor:-q:v 1\"");
        }

        if (UseBrowserCookies)
        {
            extraFlags.Append($" --cookies-from-browser {ResolveBrowserName()}");
        }

        // Внедряем эти дополнительные флаги в формат
        string flagsString = extraFlags.ToString();

        var progress = new Progress<DownloadProgress>(p =>
        {
            _dispatcherQueue.TryEnqueue(() =>
            {
                ProgressValue = p.Percent;
                ProgressText = $"{p.Percent:F1}%";
                _taskbarProgressService?.SetProgressState(TaskbarProgressState.Normal);
                _taskbarProgressService?.SetProgressPercent(p.Percent);

                if (!string.IsNullOrEmpty(p.Speed)) SpeedText = p.Speed;
                if (p.Eta != "--") EtaText = p.Eta;
                if (!string.IsNullOrEmpty(p.TotalSize)) DownloadSizeProgressText = GetDownloadProgressString(p.Percent, p.TotalSize);
                
                if (!string.IsNullOrEmpty(p.StatusLine))
                {
                    AddLog(p.StatusLine);
                    StatusText = "Загрузка...";
                }
            });
        });

        try
        {
            StatusText = "Загрузка...";
            AddLog($"Запуск загрузки: {Url}");
            AddLog($"Папка сохранения: {outputDir}");
            AddLog($"Выбранный формат: {formatSelector}");

            await _ytdlpService.DownloadAsync(
                url: Url,
                outputDirectory: outputDir,
                formatSelector: formatSelector,
                audioConvertFormat: audioConvertFormat,
                progress: progress,
                cancellationToken: _cancellationTokenSource.Token,
                extraFlags: flagsString);

            ProgressValue = 100;
            ProgressText = "100%";
            StatusText = "Загрузка завершена";
            AddLog("✓ Загрузка успешно завершена!");
        }
        catch (OperationCanceledException)
        {
            StatusText = "Отменено";
            ProgressValue = 0;
            AddLog("— Загрузка отменена пользователем.");
            _logger?.LogInformation("Загрузка отменена пользователем. URL: {Url}", Url);
            _taskbarProgressService?.Reset();
        }
        catch (Exception ex)
        {
            StatusText = "Ошибка загрузки";
            AddLog($"✗ Ошибка: {ex.Message}");
            _logger?.LogError(ex, "Критическая ошибка во время загрузки файла. URL: {Url}", Url);
            _taskbarProgressService?.SetProgressState(TaskbarProgressState.Error);
        }
        finally
        {
            IsDownloading = false;
            _taskbarProgressService?.Reset();
            _cancellationTokenSource?.Dispose();
            _cancellationTokenSource = null;
        }
    }

    private bool CanStartDownload()
        => !IsDownloading && !string.IsNullOrWhiteSpace(Url);

    /// <summary>
    /// Команда отмены текущей загрузки.
    /// </summary>
    [RelayCommand(CanExecute = nameof(IsDownloading))]
    private void CancelDownload()
    {
        if (_cancellationTokenSource != null && !_cancellationTokenSource.IsCancellationRequested)
        {
            StatusText = "Отмена...";
            _cancellationTokenSource.Cancel();
        }
    }

    /// <summary>
    /// Строит строку выбора формата для yt-dlp на основе выбранных параметров.
    /// </summary>
    private string BuildFormatSelector()
    {
        if (DownloadTypeIndex == 1)
        {
            return "bestaudio/best";
        }

        // Режим видео
        return QualityIndex switch
        {
            0 => "bestvideo+bestaudio/best",
            1 => "bestvideo[height<=1080]+bestaudio/best[height<=1080]",
            2 => "bestvideo[height<=720]+bestaudio/best[height<=720]",
            3 => "bestvideo[height<=480]+bestaudio/best[height<=480]",
            4 => "bestvideo[height<=360]+bestaudio/best[height<=360]",
            _ => "bestvideo+bestaudio/best"
        };
    }

    /// <summary>
    /// Формирует параметры авторизации для yt-dlp.
    /// Логин и пароль передаются через файл netrc, а не через аргументы
    /// командной строки: аргументы видны в списке процессов и попадали
    /// в журнал приложения.
    /// </summary>
    private void AppendAuthFlags(
        System.Text.StringBuilder extraFlags)
    {
        if (!IsAuthEnabled
            || SelectedAuthPresetIndex < 0
            || SelectedAuthPresetIndex >= AuthPresets.Count)
        {
            return;
        }

        AuthPreset preset = AuthPresets[SelectedAuthPresetIndex];

        if (string.IsNullOrWhiteSpace(preset.Url)
            || string.IsNullOrWhiteSpace(preset.Login)
            || string.IsNullOrWhiteSpace(preset.Password))
        {
            return;
        }

        if (!_netrcFile.TryWrite(
                preset.Url,
                preset.Login,
                preset.Password,
                out string netrcPath,
                out string error))
        {
            _logger?.LogWarning(
                "Не удалось подготовить файл учётных данных для узла {Url}: {Reason}",
                preset.Url,
                error);

            return;
        }

        extraFlags.Append($" --netrc-location \"{netrcPath}\"");
    }


    /// <summary>
    /// Возвращает строку формата аудио для параметра --audio-format yt-dlp.
    /// </summary>
    private string GetAudioFormatString()
    {
        return AudioFormatIndex switch
        {
            0 => "mp3",
            1 => "m4a",
            2 => "flac",
            _ => "mp3"
        };
    }

    /// <summary>
    /// Выбирает русские аудио и субтитры, если они доступны и включен режим "Видео + сабы".
    /// </summary>
    private void PrioritizeRussianFormats()
    {
        if (DownloadTypeIndex != 2) return;

        // Приоритизируем русские субтитры
        if (SubtitleFormats.Any())
        {
            SubtitleFormatGroup? ruSub = SubtitleFormats.FirstOrDefault(s => s.LanguageCode.StartsWith("ru", StringComparison.OrdinalIgnoreCase));
            if (ruSub != null)
            {
                SelectedSubtitleFormat = ruSub;
            }
            else
            {
                SelectedSubtitleFormat = SubtitleFormats.First();
            }
        }

        // Приоритизируем русскую звуковую дорожку в группе Audio
        if (AudioFormats.Any())
        {
            var ruAudioGroup = AudioFormats.FirstOrDefault(g => 
                g.Quality.Contains("Русский", StringComparison.OrdinalIgnoreCase) ||
                g.Formats.Any(f => f.Language.StartsWith("ru", StringComparison.OrdinalIgnoreCase)));

            if (ruAudioGroup != null)
            {
                SelectedAudioFormat = ruAudioGroup;
            }
            else
            {
                SelectedAudioFormat = AudioFormats.First();
            }
        }
    }

    private static string NormalizeLanguageCode(string langCode)
    {
        if (string.IsNullOrWhiteSpace(langCode)) return "";
        string code = langCode.Trim().ToLowerInvariant();

        if (code.StartsWith("ru") || code.Contains("rus")) return "ru";
        if (code.StartsWith("ja") || code.Contains("jpn") || code.Contains("japanese")) return "ja";
        if (code.StartsWith("en") || code.Contains("eng") || code.Contains("english")) return "en";
        if (code.StartsWith("de") || code.Contains("ger") || code.Contains("deu")) return "de";
        if (code.StartsWith("fr") || code.Contains("fre") || code.Contains("fra")) return "fr";
        if (code.StartsWith("es") || code.Contains("spa")) return "es";
        if (code.StartsWith("it") || code.Contains("ita")) return "it";
        if (code.StartsWith("zh") || code.Contains("chi") || code.Contains("zho")) return "zh";
        if (code.StartsWith("ko") || code.Contains("kor")) return "ko";

        int dashIndex = code.IndexOf('-');
        if (dashIndex > 0)
        {
            code = code.Substring(0, dashIndex);
        }

        return code;
    }

    private static string GetAudioTrackGroupKey(VideoFormat format)
    {
        if (format == null) return "unknown";

        string lang = NormalizeLanguageCode(format.Language);
        string note = format.Note?.Trim() ?? "";

        if (note.Contains("dash", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("audio only", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("tiny", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("medium", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("low", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("high", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("default", StringComparison.OrdinalIgnoreCase))
        {
            note = "";
        }

        if (!string.IsNullOrWhiteSpace(note))
        {
            return $"{lang}_{note.ToLowerInvariant()}";
        }

        if (!string.IsNullOrWhiteSpace(lang))
        {
            return $"{lang}_{format.FormatId}";
        }

        return format.FormatId;
    }

    private static string GetAudioTrackName(VideoFormat format)
    {
        if (format == null) return "audio";

        string lang = NormalizeLanguageCode(format.Language);
        string note = format.Note?.Trim() ?? "";

        // Фильтруем любые служебные строки yt-dlp (DASH audio, dash_clear_..., audio only и т.д.)
        if (note.Contains("dash", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("audio only", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("tiny", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("medium", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("low", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("high", StringComparison.OrdinalIgnoreCase) ||
            note.Equals("default", StringComparison.OrdinalIgnoreCase))
        {
            note = "";
        }

        if (!string.IsNullOrWhiteSpace(note) && !string.IsNullOrWhiteSpace(lang))
        {
            if (note.Equals(lang, StringComparison.OrdinalIgnoreCase))
            {
                return lang;
            }
            return $"{note} ({lang})";
        }

        if (!string.IsNullOrWhiteSpace(note))
        {
            return note;
        }

        if (!string.IsNullOrWhiteSpace(lang))
        {
            return lang;
        }

        return "audio";
    }

    partial void OnSelectedAuthPresetIndexChanged(int value)
    {
        _authStorageService.SelectedAuthPresetIndex = value;
        _authStorageService.Save();
    }

    partial void OnIsAuthEnabledChanged(bool value)
    {
        _settingsService.IsAuthEnabled = value;
        _settingsService.Save();
    }

    [RelayCommand]
    private void SaveAuthPreset()
    {
        if (string.IsNullOrWhiteSpace(NewAuthUrl) || string.IsNullOrWhiteSpace(NewAuthName))
            return;

        var preset = new AuthPreset
        {
            Url = NewAuthUrl,
            Name = NewAuthName,
            Login = NewAuthLogin,
            Password = NewAuthPassword
        };

        AuthPresets.Add(preset);
        if (_authStorageService.AuthPresets == null)
            _authStorageService.AuthPresets = new();
            
        _authStorageService.AuthPresets.Add(preset);
        _authStorageService.SelectedAuthPresetIndex = AuthPresets.Count - 1;
        _authStorageService.Save();

        SelectedAuthPresetIndex = AuthPresets.Count - 1;

        NewAuthUrl = string.Empty;
        NewAuthName = string.Empty;
        NewAuthLogin = string.Empty;
        NewAuthPassword = string.Empty;
    }

    private void AddLog(string line)
    {
        // Журнал ограничен по размеру: каждая строка вывода yt-dlp
        // добавлялась без ограничения и расходовала память.
        _dispatcherQueue.TryEnqueue(() =>
        {
            LogLines.Add(line);

            if (LogLines.Count > MaxLogLines)
            {
                LogLines.RemoveAt(0);
            }
        });
    }

    private static string GetDownloadProgressString(double percent, string totalSize)
    {
        if (string.IsNullOrEmpty(totalSize)) return "--";
        
        // Извлекаем числовую часть и единицу измерения (например, "1.50GiB" или "~1.50GiB")
        System.Text.RegularExpressions.Match match = System.Text.RegularExpressions.Regex.Match(totalSize, @"([~]?)\s*([\d.]+)\s*([a-zA-Z]+)");
        if (match.Success)
        {
            string tilde = match.Groups[1].Value;
            if (double.TryParse(match.Groups[2].Value, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out double totalVal))
            {
                string unit = match.Groups[3].Value;
                double downloadedVal = totalVal * (percent / 100.0);
                return $"{downloadedVal:F2} {unit} / {totalSize}";
            }
        }
        return $"{percent:F1}% из {totalSize}";
    }
}