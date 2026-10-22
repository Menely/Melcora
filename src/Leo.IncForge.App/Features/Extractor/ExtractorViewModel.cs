using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;

using CommunityToolkit.Mvvm.Input;

using Leo.IncForge.App.Services;
using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Entities;

using Microsoft.Extensions.Logging;

namespace Leo.IncForge.App.Features.Extractor;

/// <summary>
/// ViewModel инструмента «Экстрактор».
/// Управляет состоянием и параметрами извлечения
/// аудио-, видео- и субтитровых потоков из контейнера.
/// </summary>
public partial class ExtractorViewModel : ViewModelBase
{
    private readonly IExtractionService? _extractionService;
    private readonly ISettingsService? _settingsService;
    private readonly ITaskbarProgressService? _taskbarProgressService;
    private readonly ILogger<ExtractorViewModel>? _logger;
    private readonly ILogService? _logService;
    private CancellationTokenSource? _cancellationTokenSource;
    private readonly Microsoft.UI.Dispatching.DispatcherQueue _dispatcherQueue;

    /// <summary>
    /// Коллекция файлов, добавленных в очередь на извлечение.
    /// </summary>
    public ObservableCollection<ConversionFileItem> Files { get; } = new();

    /// <summary>
    /// Корневые узлы дерева для TreeView экстрактора.
    /// Каждый узел — файл, его дети — потоки.
    /// </summary>
    public ObservableCollection<ExtractorTreeNode>
        TreeRootNodes { get; } = [];

    /// <summary>
    /// Журнал логов для отображения в UI.
    /// </summary>
    public ObservableCollection<LogMessageItem> Logs { get; } = new();

    /// <summary>
    /// Максимальное количество записей, хранимых в журнале интерфейса.
    /// </summary>
    private const int MaxLogEntries = 1000;

    /// <summary>
    /// Глиф иконки аудиофайла (Segoe Fluent Icons).
    /// </summary>
    private const string AudioGlyph = "\uE8D6";

    /// <summary>
    /// Глиф иконки файла общего вида (Segoe Fluent Icons).
    /// </summary>
    private const string FileGlyph = "\uE714";

    [ObservableProperty]
    private string _targetDirectory = string.Empty;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsEmpty))]
    private bool _hasFiles;

    public bool IsEmpty => !HasFiles;

    [ObservableProperty]
    private string _statusText = "Ожидание файлов";

    [ObservableProperty]
    private string _currentFileTitle = string.Empty;

    [ObservableProperty]
    private string _currentFileProgressText = string.Empty;

    [ObservableProperty]
    private string _overallProgressText = string.Empty;

    [ObservableProperty]
    private double _progressValue;

    [ObservableProperty]
    private int _successCount;

    [ObservableProperty]
    private int _errorCount;

    [ObservableProperty]
    private string _estimatedTimeText = "--";

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(StartExtractionCommand))]
    [NotifyCanExecuteChangedFor(nameof(CancelExtractionCommand))]
    [NotifyPropertyChangedFor(nameof(StartButtonVisibility))]
    [NotifyPropertyChangedFor(nameof(CancelButtonVisibility))]
    private bool _isExtracting;

    public Microsoft.UI.Xaml.Visibility StartButtonVisibility => IsExtracting ? Microsoft.UI.Xaml.Visibility.Collapsed : Microsoft.UI.Xaml.Visibility.Visible;
    public Microsoft.UI.Xaml.Visibility CancelButtonVisibility => IsExtracting ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    // Настройки извлечения
    [ObservableProperty] private bool _extractVideo = true;
    [ObservableProperty] private bool _extractAudio = true;
    [ObservableProperty] private bool _extractSubtitles = true;
    [ObservableProperty] private bool _extractFonts = true;
    [ObservableProperty] private bool _packToContainers = false;
    [ObservableProperty] private bool _createSubfolder = true;

    // Списки параметров фильтрации для каждого типа
    public ObservableCollection<FilterOptionItem> VideoLanguages { get; } = [];
    public ObservableCollection<FilterOptionItem> VideoCodecs { get; } = [];
    public ObservableCollection<FilterOptionItem> VideoTitles { get; } = [];

    public ObservableCollection<FilterOptionItem> AudioLanguages { get; } = [];
    public ObservableCollection<FilterOptionItem> AudioCodecs { get; } = [];
    public ObservableCollection<FilterOptionItem> AudioTitles { get; } = [];

    public ObservableCollection<FilterOptionItem> SubtitleLanguages { get; } = [];
    public ObservableCollection<FilterOptionItem> SubtitleCodecs { get; } = [];
    public ObservableCollection<FilterOptionItem> SubtitleTitles { get; } = [];

    public ObservableCollection<FilterOptionItem> FontLanguages { get; } = [];
    public ObservableCollection<FilterOptionItem> FontCodecs { get; } = [];
    public ObservableCollection<FilterOptionItem> FontTitles { get; } = [];

    [ObservableProperty] private int _videoLanguagesSelectedCount;
    [ObservableProperty] private int _videoCodecsSelectedCount;
    [ObservableProperty] private int _videoTitlesSelectedCount;

    [ObservableProperty] private int _audioLanguagesSelectedCount;
    [ObservableProperty] private int _audioCodecsSelectedCount;
    [ObservableProperty] private int _audioTitlesSelectedCount;

    [ObservableProperty] private int _subtitleLanguagesSelectedCount;
    [ObservableProperty] private int _subtitleCodecsSelectedCount;
    [ObservableProperty] private int _subtitleTitlesSelectedCount;

    [ObservableProperty] private int _fontLanguagesSelectedCount;
    [ObservableProperty] private int _fontCodecsSelectedCount;
    [ObservableProperty] private int _fontTitlesSelectedCount;

    [ObservableProperty]
    private string _selectionStatsText = "Выделено: 0 (0 Б)";

    /// <summary>
    /// Инициализирует экземпляр <see cref="ExtractorViewModel"/> с внедрением зависимостей.
    /// </summary>
    public ExtractorViewModel(
        IExtractionService extractionService,
        ISettingsService settingsService,
        ITaskbarProgressService? taskbarProgressService = null,
        ILogService? logService = null,
        ILogger<ExtractorViewModel>? logger = null)
    {
        _extractionService = extractionService;
        _settingsService = settingsService;
        _taskbarProgressService = taskbarProgressService;
        _logger = logger;
        _logService = logService;
        _dispatcherQueue = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread();

        if (_settingsService != null)
        {
            _extractVideo = _settingsService.ExtractVideo;
            _extractAudio = _settingsService.ExtractAudio;
            _extractSubtitles = _settingsService.ExtractSubtitles;
            _extractFonts = _settingsService.ExtractFonts;
            _packToContainers = _settingsService.PackToContainers;
            _createSubfolder = _settingsService.CreateSubfolder;
        }

        if (logService != null)
        {
            logService.LogReceived += OnLogReceived;
        }

        Files.CollectionChanged += (s, e) =>
        {
            HasFiles = Files.Count > 0;
            StartExtractionCommand.NotifyCanExecuteChanged();
        };

        TreeRootNodes.CollectionChanged += (s, e) =>
        {
            HasFiles = TreeRootNodes.Count > 0;
            StartExtractionCommand.NotifyCanExecuteChanged();
        };

        // Папка по умолчанию
        TargetDirectory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "Leo IncForge", "Extracted");
    }

    partial void OnExtractVideoChanged(bool value) { SaveSetting(s => s.ExtractVideo = value); ApplyStreamFilters(); }
    partial void OnExtractAudioChanged(bool value) { SaveSetting(s => s.ExtractAudio = value); ApplyStreamFilters(); }
    partial void OnExtractSubtitlesChanged(bool value) { SaveSetting(s => s.ExtractSubtitles = value); ApplyStreamFilters(); }
    partial void OnExtractFontsChanged(bool value) { SaveSetting(s => s.ExtractFonts = value); ApplyStreamFilters(); }
    partial void OnPackToContainersChanged(bool value) => SaveSetting(s => s.PackToContainers = value);
    partial void OnCreateSubfolderChanged(bool value) => SaveSetting(s => s.CreateSubfolder = value);



    private void SaveSetting(Action<ISettingsService> updateAction)
    {
        if (_settingsService != null)
        {
            updateAction(_settingsService);
            _settingsService.Save();
        }
    }

    private void OnLogReceived(LogMessage msg)
    {
        // Коллекция ограничена по размеру: журнал растёт на каждой строке
        // вывода ffmpeg и без ограничения расходует память.
        if (Logs.Count >= MaxLogEntries)
        {
            return;
        }

        _dispatcherQueue?.TryEnqueue(() =>
        {
            Logs.Add(new LogMessageItem
            {
                FormattedTimestamp = msg.FormattedTimestamp,
                Level = msg.Level,
                Message = msg.Message
            });

            if (Logs.Count > MaxLogEntries)
            {
                Logs.RemoveAt(0);
            }
        });
    }

    /// <summary>
    /// Добавляет запись в журнал интерфейса из обработчика элемента управления.
    /// </summary>
    /// <param name="level">Уровень сообщения.</param>
    /// <param name="message">Текст сообщения.</param>
    public void AddLogLine(string level, string message)
    {
        OnLogReceived(new LogMessage
        {
            Timestamp = DateTime.Now,
            Level = level,
            Message = message
        });
    }

    /// <summary>
    /// Добавляет файлы в дерево и запускает фоновое определение их потоков.
    /// </summary>
    public void AddFiles(IEnumerable<string> filePaths)
    {
        List<ExtractorTreeNode> newNodes = CreateFileNodes(filePaths);

        if (newNodes.Count == 0 || _extractionService is null)
        {
            return;
        }

        _ = Task.Run(() => AnalyzeStreamsAsync(newNodes));
    }

    /// <summary>
    /// Создаёт узлы дерева для новых файлов, пропуская дубликаты.
    /// </summary>
    private List<ExtractorTreeNode> CreateFileNodes(IEnumerable<string> filePaths)
    {
        var newNodes = new List<ExtractorTreeNode>();

        foreach (string path in filePaths)
        {
            if (IsDuplicate(path))
            {
                continue;
            }

            string sizeStr = string.Empty;
            try
            {
                long size = new FileInfo(path).Length;
                sizeStr = FormatFileSize(size);
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                _logger?.LogWarning(ex, "Размер файла недоступен: {Path}", path);
            }

            ExtractorTreeNode fileNode = new(
                path,
                BuildFileCaption(path),
                ResolveFileGlyph(path),
                sizeStr)
            {
                IsLoading = true,
                IsChecked = false
            };

            TreeRootNodes.Add(fileNode);
            newNodes.Add(fileNode);
        }

        return newNodes;
    }

    /// <summary>
    /// Определяет, добавлен ли файл в дерево ранее.
    /// </summary>
    private bool IsDuplicate(string path)
    {
        return TreeRootNodes.Any(node => string.Equals(
            node.FilePath,
            path,
            StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>
    /// Формирует подпись узла файла: имя и размер.
    /// </summary>
    private static string BuildFileCaption(string path)
    {
        string fileName = Path.GetFileName(path);

        try
        {
            long size = new FileInfo(path).Length;
            return $"{fileName} ({FormatFileSize(size)})";
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            // Размер недоступен: файл может быть занят или запрещён к чтению.
            return fileName;
        }
    }

    /// <summary>
    /// Возвращает глиф иконки по расширению файла.
    /// </summary>
    private static string ResolveFileGlyph(string path)
    {
        return Path.GetExtension(path).ToLowerInvariant() switch
        {
            ".mp3" or ".wav" or ".flac" or ".aac" or ".m4a" or ".ogg" => AudioGlyph,
            _ => FileGlyph
        };
    }

    /// <summary>
    /// Определяет состав потоков для каждого нового файла.
    /// Выполняется в фоновом потоке: ffprobe запускает внешний процесс,
    /// и ожидание его результата не должно блокировать интерфейс.
    /// </summary>
    private async Task AnalyzeStreamsAsync(IReadOnlyList<ExtractorTreeNode> nodes)
    {
        foreach (ExtractorTreeNode fileNode in nodes)
        {
            try
            {
                IReadOnlyList<MediaStreamInfo> streams = await _extractionService!
                    .GetMediaInfoAsync(fileNode.FilePath)
                    .ConfigureAwait(false);

                _dispatcherQueue.TryEnqueue(() => ApplyStreams(fileNode, streams));
            }
            catch (Exception ex)
            {
                _logger?.LogError(ex, "Ошибка анализа файла: {Path}", fileNode.FilePath);

                _dispatcherQueue.TryEnqueue(() => fileNode.IsLoading = false);
            }
        }
    }

    /// <summary>
    /// Наполняет узел файла потомками-потоками и применяет фильтры.
    /// </summary>
    private void ApplyStreams(ExtractorTreeNode fileNode, IReadOnlyList<MediaStreamInfo> streams)
    {
        foreach (MediaStreamInfo stream in streams)
        {
            string codec = stream.Codec;
            string title = stream.Title;
            string lang = stream.Language;

            if (stream.Type == "attachment")
            {
                string attachName = !string.IsNullOrEmpty(stream.Filename) ? stream.Filename : stream.Title;
                if (!string.IsNullOrEmpty(attachName))
                {
                    codec = Path.GetExtension(attachName).ToLowerInvariant();
                    title = Path.GetFileNameWithoutExtension(attachName);
                }
            }

            var trackNode = new ExtractorTreeNode(
                fileNode.FilePath,
                stream.Index,
                stream.Type,
                FormatTrackLabel(stream),
                GetTrackIconGlyph(stream.Type),
                codec,
                lang,
                title)
            {
                IsChecked = false,
                OnNodeCheckStateChanged = OnTrackCheckStateChanged
            };

            fileNode.AddChild(trackNode);
        }

        fileNode.IsLoading = false;
        fileNode.IsExpanded = true;
        ApplyStreamFilters();
    }

    private bool _isUpdatingFilters;

    /// <summary>
    /// Активные правила множественного выбора по категориям и свойствам (архитектура k-tools).
    /// </summary>
    private readonly Dictionary<string, Dictionary<string, HashSet<string>>> _activeRules = new(StringComparer.OrdinalIgnoreCase)
    {
        ["video"] = new(StringComparer.OrdinalIgnoreCase)
        {
            ["Language"] = new(StringComparer.OrdinalIgnoreCase),
            ["Codec"] = new(StringComparer.OrdinalIgnoreCase),
            ["Title"] = new(StringComparer.OrdinalIgnoreCase)
        },
        ["audio"] = new(StringComparer.OrdinalIgnoreCase)
        {
            ["Language"] = new(StringComparer.OrdinalIgnoreCase),
            ["Codec"] = new(StringComparer.OrdinalIgnoreCase),
            ["Title"] = new(StringComparer.OrdinalIgnoreCase)
        },
        ["subtitle"] = new(StringComparer.OrdinalIgnoreCase)
        {
            ["Language"] = new(StringComparer.OrdinalIgnoreCase),
            ["Codec"] = new(StringComparer.OrdinalIgnoreCase),
            ["Title"] = new(StringComparer.OrdinalIgnoreCase)
        },
        ["attachment"] = new(StringComparer.OrdinalIgnoreCase)
        {
            ["Language"] = new(StringComparer.OrdinalIgnoreCase),
            ["Codec"] = new(StringComparer.OrdinalIgnoreCase),
            ["Title"] = new(StringComparer.OrdinalIgnoreCase)
        }
    };

    /// <summary>
    /// Применяет видимость потоков по тумблерам и синхронизирует списки фильтров.
    /// </summary>
    public void ApplyStreamFilters()
    {
        if (_isUpdatingFilters) return;
        _isUpdatingFilters = true;

        try
        {
            UpdateAllFilterLists();
            
            // Скрываем или показываем потоки в зависимости от глобальных тумблеров
            foreach (var fileNode in TreeRootNodes)
            {
                foreach (var trackNode in fileNode.Children)
                {
                    bool typeAllowed = trackNode.TrackType switch
                    {
                        "video" => ExtractVideo,
                        "audio" => ExtractAudio,
                        "subtitle" => ExtractSubtitles,
                        "attachment" => ExtractFonts,
                        _ => true
                    };
                    trackNode.IsVisible = typeAllowed;
                    if (!typeAllowed) trackNode.IsChecked = false;
                }
                fileNode.RefreshCheckState();
            }
        }
        finally
        {
            _isUpdatingFilters = false;
        }

        // Применяем активные правила ко всем категориям дорожек
        ApplyRules();
    }

    /// <summary>
    /// Собирает доступные варианты фильтров из дерева и обновляет коллекции в UI.
    /// </summary>
    private void UpdateAllFilterLists()
    {
        var available = new Dictionary<string, Dictionary<string, HashSet<string>>>(StringComparer.OrdinalIgnoreCase)
        {
            ["video"] = new(StringComparer.OrdinalIgnoreCase)
            {
                ["Language"] = new(StringComparer.OrdinalIgnoreCase),
                ["Codec"] = new(StringComparer.OrdinalIgnoreCase),
                ["Title"] = new(StringComparer.OrdinalIgnoreCase)
            },
            ["audio"] = new(StringComparer.OrdinalIgnoreCase)
            {
                ["Language"] = new(StringComparer.OrdinalIgnoreCase),
                ["Codec"] = new(StringComparer.OrdinalIgnoreCase),
                ["Title"] = new(StringComparer.OrdinalIgnoreCase)
            },
            ["subtitle"] = new(StringComparer.OrdinalIgnoreCase)
            {
                ["Language"] = new(StringComparer.OrdinalIgnoreCase),
                ["Codec"] = new(StringComparer.OrdinalIgnoreCase),
                ["Title"] = new(StringComparer.OrdinalIgnoreCase)
            },
            ["attachment"] = new(StringComparer.OrdinalIgnoreCase)
            {
                ["Language"] = new(StringComparer.OrdinalIgnoreCase),
                ["Codec"] = new(StringComparer.OrdinalIgnoreCase),
                ["Title"] = new(StringComparer.OrdinalIgnoreCase)
            }
        };

        // Шаг 1: Собираем доступные варианты из дерева
        foreach (var fileNode in TreeRootNodes)
        {
            foreach (var trackNode in fileNode.Children)
            {
                if (trackNode.TrackType == "video" && ExtractVideo)
                    CollectTrackOptions(trackNode, available["video"]["Language"], available["video"]["Codec"], available["video"]["Title"]);
                else if (trackNode.TrackType == "audio" && ExtractAudio)
                    CollectTrackOptions(trackNode, available["audio"]["Language"], available["audio"]["Codec"], available["audio"]["Title"]);
                else if (trackNode.TrackType == "subtitle" && ExtractSubtitles)
                    CollectTrackOptions(trackNode, available["subtitle"]["Language"], available["subtitle"]["Codec"], available["subtitle"]["Title"]);
                else if (trackNode.TrackType == "attachment" && ExtractFonts)
                    CollectTrackOptions(trackNode, available["attachment"]["Language"], available["attachment"]["Codec"], available["attachment"]["Title"]);
            }
        }

        // Шаг 2: Удаляем устаревшие правила фильтров, которых больше нет в файлах
        PruneObsoleteRules(available);

        // Шаг 3: Обновляем коллекции UI с сохранением и синхронизацией выбора
        UpdateFilterList(VideoLanguages, available["video"]["Language"], "video", "Language");
        UpdateFilterList(VideoCodecs, available["video"]["Codec"], "video", "Codec");
        UpdateFilterList(VideoTitles, available["video"]["Title"], "video", "Title");
        
        UpdateFilterList(AudioLanguages, available["audio"]["Language"], "audio", "Language");
        UpdateFilterList(AudioCodecs, available["audio"]["Codec"], "audio", "Codec");
        UpdateFilterList(AudioTitles, available["audio"]["Title"], "audio", "Title");
        
        UpdateFilterList(SubtitleLanguages, available["subtitle"]["Language"], "subtitle", "Language");
        UpdateFilterList(SubtitleCodecs, available["subtitle"]["Codec"], "subtitle", "Codec");
        UpdateFilterList(SubtitleTitles, available["subtitle"]["Title"], "subtitle", "Title");
        
        UpdateFilterList(FontLanguages, available["attachment"]["Language"], "attachment", "Language");
        UpdateFilterList(FontCodecs, available["attachment"]["Codec"], "attachment", "Codec");
        UpdateFilterList(FontTitles, available["attachment"]["Title"], "attachment", "Title");

        UpdateFilterCounts();
    }

    /// <summary>
    /// Автоматически удаляет устаревшие правила фильтрации, значений которых нет в текущих файлах
    /// (предотвращает появление фантомных бейджей по логике k-tools).
    /// </summary>
    private void PruneObsoleteRules(Dictionary<string, Dictionary<string, HashSet<string>>> currentAvailable)
    {
        foreach (var (category, catRules) in _activeRules)
        {
            if (!currentAvailable.TryGetValue(category, out var catAvailable))
            {
                foreach (var propSet in catRules.Values) propSet.Clear();
                continue;
            }

            foreach (var (propKey, selectedValues) in catRules)
            {
                if (!catAvailable.TryGetValue(propKey, out var availableValues) || availableValues.Count == 0)
                {
                    selectedValues.Clear();
                    continue;
                }

                selectedValues.RemoveWhere(val => !availableValues.Contains(val));
            }
        }
    }

    private void CollectTrackOptions(
        ExtractorTreeNode trackNode, 
        HashSet<string> langs, 
        HashSet<string> codecs, 
        HashSet<string> titles)
    {
        string lang = string.IsNullOrWhiteSpace(trackNode.Language) || trackNode.Language.Equals("und", StringComparison.OrdinalIgnoreCase) 
            ? "UND" 
            : trackNode.Language.ToUpperInvariant();
        langs.Add(lang);

        if (!string.IsNullOrWhiteSpace(trackNode.Codec))
        {
            codecs.Add(trackNode.Codec.ToUpperInvariant());
        }

        if (!string.IsNullOrWhiteSpace(trackNode.TrackTitle))
        {
            titles.Add(trackNode.TrackTitle);
        }
    }

    private void OnTrackCheckStateChanged(ExtractorTreeNode node)
    {
        // Ручное переключение чекбокса в дереве НЕ сбрасывает и НЕ перезаписывает правила фильтров.
        // Это обеспечивает стабильность и независимость фильтров согласно логике k-tools.
    }

    /// <summary>
    /// Обработчик переключения чекбокса правила фильтрации.
    /// Обновляет набор активных правил и применяет множественный выбор к дереву дорожек.
    /// </summary>
    private void OnFilterRuleChanged(string trackType, string filterCategory, FilterOptionItem filter)
    {
        if (_isUpdatingFilters) return;

        if (_activeRules.TryGetValue(trackType, out var catRules) &&
            catRules.TryGetValue(filterCategory, out var activeVals))
        {
            if (filter.IsSelected)
            {
                activeVals.Add(filter.Name);
            }
            else
            {
                activeVals.Remove(filter.Name);
            }
        }

        ApplyRules(trackType);
    }

    /// <summary>
    /// Проверяет, удовлетворяет ли узел дорожки хотя бы одному активному правилу фильтрации
    /// для своей категории (логика множественного выбора по образцу k-tools).
    /// </summary>
    public bool MatchesFilterRules(ExtractorTreeNode trackNode)
    {
        if (string.IsNullOrEmpty(trackNode.TrackType)) return false;
        if (!_activeRules.TryGetValue(trackNode.TrackType, out var catRules)) return false;

        bool hasAnyActiveRule = catRules.Values.Any(r => r.Count > 0);
        if (!hasAnyActiveRule) return false;

        foreach (var (propKey, selectedVals) in catRules)
        {
            if (selectedVals.Count == 0) continue;

            string trackVal = propKey switch
            {
                "Language" => string.IsNullOrWhiteSpace(trackNode.Language) || trackNode.Language.Equals("und", StringComparison.OrdinalIgnoreCase)
                    ? "UND"
                    : trackNode.Language.ToUpperInvariant(),
                "Codec" => !string.IsNullOrWhiteSpace(trackNode.Codec) ? trackNode.Codec.ToUpperInvariant() : string.Empty,
                "Title" => trackNode.TrackTitle ?? string.Empty,
                _ => string.Empty
            };

            if (selectedVals.Contains(trackVal))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>
    /// Применяет активные правила фильтрации к дорожкам дерева.
    /// Если в категории есть активные правила — дорожкам присваивается результат сопоставления.
    /// Если в категории нет ни одного активного правила — выбор снимается с дорожек этой категории.
    /// </summary>
    public void ApplyRules(string? targetCategory = null)
    {
        if (_isUpdatingFilters) return;
        _isUpdatingFilters = true;

        try
        {
            foreach (var fileNode in TreeRootNodes)
            {
                foreach (var trackNode in fileNode.Children)
                {
                    if (string.IsNullOrEmpty(trackNode.TrackType) || !trackNode.IsVisible) continue;
                    if (targetCategory != null && !trackNode.TrackType.Equals(targetCategory, StringComparison.OrdinalIgnoreCase)) continue;

                    if (_activeRules.TryGetValue(trackNode.TrackType, out var catRules))
                    {
                        bool hasAnyActiveRule = catRules.Values.Any(ruleSet => ruleSet.Count > 0);
                        if (hasAnyActiveRule)
                        {
                            trackNode.IsChecked = MatchesFilterRules(trackNode);
                        }
                        else
                        {
                            trackNode.IsChecked = false;
                        }
                    }
                }
                fileNode.RefreshCheckState();
            }

            UpdateFilterCounts();
        }
        finally
        {
            _isUpdatingFilters = false;
        }
    }

    /// <summary>
    /// Полностью очищает все правила фильтрации по всем категориям (аналог ClearAllRules из k-tools).
    /// </summary>
    public void ClearAllRules()
    {
        foreach (var cat in _activeRules.Values)
        {
            foreach (var prop in cat.Values)
            {
                prop.Clear();
            }
        }
        UpdateFilterCounts();
    }

    private void UpdateFilterCounts()
    {
        VideoLanguagesSelectedCount = _activeRules["video"]["Language"].Count;
        VideoCodecsSelectedCount = _activeRules["video"]["Codec"].Count;
        VideoTitlesSelectedCount = _activeRules["video"]["Title"].Count;

        AudioLanguagesSelectedCount = _activeRules["audio"]["Language"].Count;
        AudioCodecsSelectedCount = _activeRules["audio"]["Codec"].Count;
        AudioTitlesSelectedCount = _activeRules["audio"]["Title"].Count;

        SubtitleLanguagesSelectedCount = _activeRules["subtitle"]["Language"].Count;
        SubtitleCodecsSelectedCount = _activeRules["subtitle"]["Codec"].Count;
        SubtitleTitlesSelectedCount = _activeRules["subtitle"]["Title"].Count;

        FontLanguagesSelectedCount = _activeRules["attachment"]["Language"].Count;
        FontCodecsSelectedCount = _activeRules["attachment"]["Codec"].Count;
        FontTitlesSelectedCount = _activeRules["attachment"]["Title"].Count;
    }

    private void UpdateFilterList(
        ObservableCollection<FilterOptionItem> collection, 
        HashSet<string> newItems, 
        string trackType, 
        string filterCategory)
    {
        List<string> sorted = newItems.OrderBy(x => x).ToList();
        var activeSet = _activeRules.TryGetValue(trackType, out var cRules) && cRules.TryGetValue(filterCategory, out var sVals)
            ? sVals
            : null;

        // Удаляем элементы, которых больше нет
        for (int i = collection.Count - 1; i >= 0; i--)
        {
            if (!sorted.Contains(collection[i].Name))
            {
                collection.RemoveAt(i);
            }
        }

        // Добавляем новые элементы или обновляем их выбор из активных правил
        foreach (var item in sorted)
        {
            bool isSelectedInRules = activeSet?.Contains(item) == true;
            var existing = collection.FirstOrDefault(x => string.Equals(x.Name, item, StringComparison.OrdinalIgnoreCase));

            if (existing == null)
            {
                collection.Add(new FilterOptionItem(item, isSelectedInRules, (toggledFilter) => 
                {
                    _dispatcherQueue.TryEnqueue(() => OnFilterRuleChanged(trackType, filterCategory, toggledFilter));
                }));
            }
            else
            {
                existing.SetIsSelectedWithoutNotify(isSelectedInRules);
            }
        }
    }

    /// <summary>
    /// Форматирует метку потока аналогично
    /// _format_track_label_data из k-tools.
    /// Формат: "Видео #0 · AVC/H.264 · 1920x1080 · title"
    /// </summary>
    private static string FormatTrackLabel(
        MediaStreamInfo stream
    )
    {
        var parts = new List<string>();

        // Тип и индекс
        string typeName = stream.Type switch
        {
            "video" => "Видео",
            "audio" => "Аудио",
            "subtitle" => "Субтитры",
            "attachment" => "Шрифт",
            _ => "Поток"
        };
        parts.Add($"{typeName} #{stream.Index}");

        // Кодек
        if (!string.IsNullOrEmpty(stream.Codec))
        {
            if (stream.Type == "attachment"
                && !string.IsNullOrEmpty(stream.Filename))
            {
                parts.Add(stream.Filename);
            }
            else if (stream.Type != "attachment")
            {
                parts.Add(
                    stream.Codec.ToUpperInvariant());
            }
        }

        // Язык (не для видео и вложений)
        if (!string.IsNullOrEmpty(stream.Language)
            && stream.Type != "video"
            && stream.Type != "attachment")
        {
            parts.Add(stream.Language.ToUpperInvariant());
        }

        // Разрешение (только видео)
        if (stream.Type == "video"
            && stream.Width > 0
            && stream.Height > 0)
        {
            parts.Add($"{stream.Width}x{stream.Height}");
        }

        // Каналы (только аудио)
        if (stream.Type == "audio" && stream.Channels > 0)
        {
            parts.Add($"{stream.Channels} ch");
        }

        // Название в кавычках
        if (!string.IsNullOrEmpty(stream.Title))
        {
            parts.Add($"\"{stream.Title}\"");
        }

        return string.Join(" • ", parts);
    }

    /// <summary>
    /// Возвращает глиф иконки по типу потока (соответствует k-tools).
    /// </summary>
    private static string GetTrackIconGlyph(string type)
    {
        return type switch
        {
            "video" => "\uE714",
            "audio" => "\uE7F6",
            "subtitle" => "\uE8D2",
            "attachment" => "\uE723",
            _ => "\uE8A5"
        };
    }

    /// <summary>
    /// Форматирует размер файла в человекочитаемый вид.
    /// </summary>
    private static string FormatFileSize(long bytes)
    {
        string[] sizes = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
        double len = bytes;
        int order = 0;
        while (len >= 1024 && order < sizes.Length - 1)
        {
            order++;
            len /= 1024;
        }
        return $"{len:0.##} {sizes[order]}";
    }

    [RelayCommand]
    private void ClearFiles()
    {
        TreeRootNodes.Clear();
        Files.Clear();
        ClearAllRules();
        UpdateSelectionStatistics(
            new List<ConversionFileItem>());
        ApplyStreamFilters();
    }

    [RelayCommand]
    private void RemoveFile(ConversionFileItem item)
    {
        Files.Remove(item);
    }

    [RelayCommand]
    private void RemoveTreeNode(ExtractorTreeNode node)
    {
        TreeRootNodes.Remove(node);
        ApplyStreamFilters();
    }

    public void UpdateSelectionStatistics(IList<ConversionFileItem> selectedItems)
    {
        if (selectedItems == null || selectedItems.Count == 0)
        {
            SelectionStatsText = $"Всего: {Files.Count}";
            return;
        }

        long totalSize = 0;
        foreach (ConversionFileItem item in selectedItems)
        {
            try
            {
                FileInfo fi = new(item.FilePath);
                if (fi.Exists)
                {
                    totalSize += fi.Length;
                }
            }
            catch (Exception ex)
            {
                _logger?.LogWarning(
                    ex,
                    "Не удалось определить размер файла {FilePath} для расчёта статистики выделения.",
                    item.FilePath);
            }
        }
        SelectionStatsText = $"Выделено: {selectedItems.Count} ({FormatSize(totalSize)})";
    }

    private static string FormatSize(long bytes)
    {
        string[] sizes = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
        double len = bytes;
        int order = 0;
        while (len >= 1024 && order < sizes.Length - 1)
        {
            order++;
            len /= 1024;
        }
        return $"{len:0.##} {sizes[order]}";
    }

    private bool CanStartExtraction() => HasFiles && !IsExtracting;

    /// <summary>
    /// Сведения о файле, извлечение которого завершилось ошибкой.
    /// </summary>
    /// <param name="Path">Путь к файлу.</param>
    /// <param name="Reason">Причина неудачи.</param>
    public sealed record FailedFileInfo(string Path, string Reason);

    /// <summary>
    /// Коллекция файлов, из которых не удалось извлечь потоки.
    /// </summary>
    public ObservableCollection<FailedFileInfo> FailedFiles { get; } = new();

    /// <summary>
    /// Запускает извлечение потоков из всех файлов дерева.
    /// </summary>
    [RelayCommand(CanExecute = nameof(CanStartExtraction))]
    private async Task StartExtractionAsync()
    {
        if (_extractionService is null || TreeRootNodes.Count == 0)
        {
            return;
        }

        List<ExtractionJob> jobs = BuildExtractionJobs();

        if (jobs.Count == 0)
        {
            StatusText = "Нет файлов для извлечения";
            return;
        }

        using var cts = new CancellationTokenSource();
        _cancellationTokenSource = cts;

        Stopwatch stopwatch = Stopwatch.StartNew();

        BeginExtractionSession();

        try
        {
            IReadOnlyList<ExtractionResult> results = await _extractionService.ExtractAsync(
                jobs,
                CreateProgress(jobs.Count, stopwatch),
                cts.Token);

            FinishExtractionSession(jobs, results, stopwatch);
        }
        catch (OperationCanceledException)
        {
            _logger?.LogInformation("Извлечение потоков отменено пользователем.");
            StatusText = "Отменено пользователем";
            _taskbarProgressService?.Reset();
        }
        catch (TimeoutException ex)
        {
            _logger?.LogError(ex, "Превышено время извлечения потоков.");
            StatusText = "Превышено время выполнения операции";
        }
        catch (Exception ex)
        {
            _logger?.LogError(ex, "Ошибка массового извлечения.");
            StatusText = "Ошибка выполнения";
            _taskbarProgressService?.SetProgressState(TaskbarProgressState.Error);
        }
        finally
        {
            IsExtracting = false;
            _taskbarProgressService?.Reset();

            if (ReferenceEquals(_cancellationTokenSource, cts))
            {
                _cancellationTokenSource = null;
            }
        }
    }

    /// <summary>
    /// Строит задания извлечения по дереву файлов.
    /// Именно дерево содержит потоки, отмеченные пользователем.
    /// </summary>
    private List<ExtractionJob> BuildExtractionJobs()
    {
        var jobs = new List<ExtractionJob>(TreeRootNodes.Count);

        foreach (ExtractorTreeNode fileNode in TreeRootNodes)
        {
            jobs.Add(ExtractionJob.Create(
                fileNode.FilePath,
                TargetDirectory,
                ExtractVideo,
                ExtractAudio,
                ExtractSubtitles,
                ExtractFonts,
                PackToContainers,
                CreateSubfolder,
                CollectSelectedStreamIndices(fileNode)));
        }

        return jobs;
    }

    /// <summary>
    /// Возвращает индексы потоков, отмеченных пользователем у файла.
    /// </summary>
    private static List<int> CollectSelectedStreamIndices(ExtractorTreeNode fileNode)
    {
        return fileNode.Children
            .Where(child => !child.IsFileNode
                            && child.IsVisible
                            && child.IsChecked == true
                            && child.TrackIndex >= 0)
            .Select(child => child.TrackIndex)
            .Distinct()
            .OrderBy(index => index)
            .ToList();
    }

    /// <summary>
    /// Переводит интерфейс в состояние выполняемого извлечения.
    /// </summary>
    private void BeginExtractionSession()
    {
        IsExtracting = true;
        StatusText = "Извлечение...";
        ProgressValue = 0;
        SuccessCount = 0;
        ErrorCount = 0;
        EstimatedTimeText = "--";
        FailedFiles.Clear();
    }

    /// <summary>
    /// Создаёт источник прогресса с агрегацией по всем файлам.
    /// Процент текущего файла сам по себе приводил к скачкам индикатора.
    /// </summary>
    private IProgress<ExtractionProgress> CreateProgress(int totalJobs, Stopwatch stopwatch)
    {
        return new Progress<ExtractionProgress>(report =>
        {
            _dispatcherQueue?.TryEnqueue(() =>
            {
                double overall = ((report.CompletedJobs * 100.0) + report.PercentComplete) / totalJobs;
                overall = Math.Clamp(overall, 0, 100);

                CurrentFileTitle = report.FileName;
                OverallProgressText = $"{report.CompletedJobs} / {totalJobs} ({report.PercentComplete:F0}%)";
                ProgressValue = overall;

                _taskbarProgressService?.SetProgressState(TaskbarProgressState.Normal);
                _taskbarProgressService?.SetProgressPercent(overall);

                UpdateEstimatedTime(overall, stopwatch);
            });
        });
    }

    /// <summary>
    /// Пересчитывает оценку оставшегося времени по факту выполнения.
    /// </summary>
    private void UpdateEstimatedTime(double progress, Stopwatch stopwatch)
    {
        if (progress <= 0)
        {
            return;
        }

        double elapsed = stopwatch.Elapsed.TotalSeconds;
        double remaining = Math.Max(0, ((elapsed / progress) * 100.0) - elapsed);

        EstimatedTimeText = TimeSpan.FromSeconds(remaining).ToString(@"hh\:mm\:ss");
    }

    /// <summary>
    /// Заполняет итоговое состояние интерфейса по результатам извлечения.
    /// </summary>
    private void FinishExtractionSession(
        List<ExtractionJob> jobs,
        IReadOnlyList<ExtractionResult> results,
        Stopwatch stopwatch)
    {
        stopwatch.Stop();
        EstimatedTimeText = stopwatch.Elapsed.ToString(@"hh\:mm\:ss");

        foreach (ExtractionResult result in results.Where(item => !item.IsSuccess))
        {
            FailedFiles.Add(new FailedFileInfo(
                ResolveJobPath(jobs, result.JobId),
                string.IsNullOrWhiteSpace(result.ErrorMessage)
                    ? "Неизвестная ошибка извлечения"
                    : result.ErrorMessage));
        }

        SuccessCount = results.Count(result => result.IsSuccess);
        ErrorCount = results.Count(result => !result.IsSuccess);

        StatusText = ErrorCount > 0 ? $"Завершено с ошибками ({ErrorCount})" : "Завершено";
        ProgressValue = 100;
        OverallProgressText = $"{jobs.Count} / {jobs.Count} (100%)";
        CurrentFileTitle = "Извлечение завершено";
    }

    /// <summary>
    /// Определяет исходный путь, соответствующий результату извлечения.
    /// </summary>
    private static string ResolveJobPath(List<ExtractionJob> jobs, Guid jobId)
    {
        return jobs.FirstOrDefault(job => job.Id == jobId)?.InputFilePath ?? string.Empty;
    }

    /// <summary>
    /// Отменяет выполняющееся извлечение.
    /// </summary>
    [RelayCommand(CanExecute = nameof(IsExtracting))]
    private void CancelExtraction()
    {
        _cancellationTokenSource?.Cancel();
    }
}

