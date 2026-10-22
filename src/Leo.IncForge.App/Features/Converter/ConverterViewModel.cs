using System.Collections.ObjectModel;
using System.Diagnostics;
using CommunityToolkit.Mvvm.Input;
using Leo.IncForge.App.Services;
using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Entities;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;

namespace Leo.IncForge.App.Features.Converter;

/// <summary>
/// ViewModel инструмента «Конвертер».
/// Управляет состоянием и параметрами конвертации
/// (Аудио, Видео, Документы).
/// </summary>
public partial class ConverterViewModel : ViewModelBase
{
    /// <summary>
    /// Форматы видео. Порядок соответствует элементам ComboBox в VideoSettingsControl.
    /// </summary>
    private static readonly string[] VideoFormats = ["MKV", "MP4", "WebM", "AVI"];

    /// <summary>
    /// Форматы аудио. Порядок соответствует элементам ComboBox в AudioSettingsControl.
    /// Ранее массив содержал только два значения, что приводило к выходу за границы
    /// при выборе WAV, FLAC, OPUS, MP3, AC3 или EAC3.
    /// </summary>
    private static readonly string[] AudioFormats = ["QAAC", "WAV", "FLAC", "OPUS", "MP3", "ALAC", "AC3", "EAC3"];

    /// <summary>
    /// Форматы документов. Порядок соответствует элементам ComboBox в DocumentSettingsControl.
    /// </summary>
    private static readonly string[] DocumentFormats = ["PDF", "DOCX", "DOC"];

    /// <summary>
    /// Форматы изображений. Порядок соответствует элементам ComboBox в PhotoSettingsControl.
    /// </summary>
    private static readonly string[] PhotoFormats = ["JPG", "JPEG", "PNG", "WEBP", "AVIF", "BMP", "HEIC"];

    /// <summary>
    /// Значения качества QAAC. Порядок соответствует элементам ComboBox в AudioSettingsControl.
    /// </summary>
    private static readonly string[] QaacQualities = ["VBR 109", "VBR 112", "VBR 127"];

    /// <summary>
    /// Значения разрядности WAV. Порядок соответствует элементам ComboBox в AudioSettingsControl.
    /// </summary>
    private static readonly string[] WavBitDepths = ["16-bit", "24-bit", "32-bit Float"];

    /// <summary>
    /// Уровни сжатия FLAC. Порядок соответствует элементам ComboBox в AudioSettingsControl.
    /// </summary>
    private static readonly string[] FlacCompressions = ["4", "6", "8", "10", "12"];

    /// <summary>
    /// Битрейты для кодеков с переменным битрейтом.
    /// Порядок соответствует элементам ComboBox в AudioSettingsControl.
    /// </summary>
    private static readonly string[] AudioBitrates = ["192k", "256k", "320k", "448k"];

    /// <summary>
    /// Значения качества изображений. Порядок соответствует элементам ComboBox в PhotoSettingsControl.
    /// </summary>
    private static readonly string[] PhotoQualities = ["100", "90", "70", "50"];

    private readonly AudioConversionService? _audioConversionService;
    private readonly VideoConversionService? _videoConversionService;
    private readonly ImageConversionService? _imageConversionService;
    private readonly DocumentConversionService? _documentConversionService;
    private readonly ISettingsService? _settingsService;
    private readonly IStatisticsService? _statisticsService;
    private readonly Leo.IncForge.Core.Abstractions.ITaskbarProgressService? _taskbarProgressService;
    private readonly ILogger<ConverterViewModel>? _logger;
    private CancellationTokenSource? _cancellationTokenSource;

    /// <summary>
    /// Сведения о файле, обработка которого завершилась ошибкой.
    /// </summary>
    /// <param name="Path">Путь к файлу.</param>
    /// <param name="Reason">Причина неудачи.</param>
    public sealed record FailedFileInfo(string Path, string Reason);

    /// <summary>
    /// Файлы, которые не удалось обработать, с указанием причины.
    /// </summary>
    public ObservableCollection<FailedFileInfo> FailedFiles { get; } = new();

    /// <summary>
    /// Коллекция файлов, добавленных в очередь на конвертацию.
    /// </summary>
    public ObservableCollection<ConversionFileItem> Files { get; } = new();

    /// <summary>
    /// Выбранная директория для сохранения результатов.
    /// </summary>
    [ObservableProperty]
    private string _targetDirectory = string.Empty;

    /// <summary>
    /// Указывает, есть ли файлы в очереди.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsEmpty))]
    private bool _hasFiles;

    /// <summary>
    /// Указывает, пуста ли очередь файлов.
    /// </summary>
    public bool IsEmpty => !HasFiles;

    /// <summary>
    /// Текущий статус выполнения операции (только общий статус).
    /// </summary>
    [ObservableProperty]
    private string _statusText = "Ожидание файлов";

    /// <summary>
    /// Название текущего конвертируемого файла.
    /// </summary>
    [ObservableProperty]
    private string _currentFileTitle = "Ожидание";

    /// <summary>
    /// Текст прогресса для текущего файла (например, "46.5%").
    /// </summary>
    [ObservableProperty]
    private string _currentFileProgressText = string.Empty;

    /// <summary>
    /// Текст общего прогресса (например, "3 / 8 (45.0%)").
    /// </summary>
    [ObservableProperty]
    private string _overallProgressText = string.Empty;

    /// <summary>
    /// Количество успешно конвертированных файлов.
    /// </summary>
    [ObservableProperty]
    private int _successCount;

    /// <summary>
    /// Количество файлов с ошибкой конвертации.
    /// </summary>
    [ObservableProperty]
    private int _errorCount;

    /// <summary>
    /// Текст с расчетным или прошедшим временем.
    /// </summary>
    [ObservableProperty]
    private string _estimatedTimeText = "--";

    /// <summary>
    /// Прогресс выполнения (0.0 - 100.0).
    /// </summary>
    [ObservableProperty]
    private double _progressValue = 0;

    /// <summary>
    /// Строка, отображающая количество файлов (например, "2 / 10").
    /// </summary>
    [ObservableProperty]
    private string _totalFilesText = "0 / 0";

    /// <summary>
    /// Строка, отображающая размер файлов (например, "500 МБ / 2 ГБ").
    /// </summary>
    [ObservableProperty]
    private string _totalSizeText = "0 МБ / 0 МБ";

    /// <summary>
    /// Индекс выбранного формата видео. 0 = MKV.
    /// </summary>
    [ObservableProperty]
    private int _videoFormatIndex;

    /// <summary>
    /// Индекс выбора аудио для видео (0 = Копировать, 1 = Не копировать).
    /// </summary>
    [ObservableProperty]
    private int _videoAudioCopyIndex;

    /// <summary>
    /// Индекс выбранного формата аудио. 0 = QAAC.
    /// </summary>
    [ObservableProperty]
    private int _audioFormatIndex;

    /// <summary>
    /// Индекс выбранного качества QAAC. 2 = VBR 127.
    /// </summary>
    [ObservableProperty]
    private int _qaacQualityIndex;

    [ObservableProperty]
    private int _documentFormatIndex;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PhotoQualityVisible))]
    [NotifyPropertyChangedFor(nameof(IsWebpLosslessVisible))]
    private int _photoFormatIndex;

    [ObservableProperty]
    private int _photoQualityIndex;

    /// <summary>
    /// Индекс выбранной разрядности WAV. 1 = 24 бита.
    /// </summary>
    [ObservableProperty]
    private int _wavBitDepthIndex = 1;

    /// <summary>
    /// Индекс выбранного уровня сжатия FLAC. 2 = 8.
    /// </summary>
    [ObservableProperty]
    private int _flacCompressionIndex = 2;

    /// <summary>
    /// Индекс выбранного битрейта для кодеков с переменным битрейтом. 1 = 256 кбит/с.
    /// </summary>
    [ObservableProperty]
    private int _bitrateIndex = 1;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PhotoQualityVisible))]
    private bool _isWebpLossless;

    public Microsoft.UI.Xaml.Visibility PhotoQualityVisible
    {
        get
        {
            // Видно только для JPG (0), JPEG (1) и WEBP (3)
            bool formatSupportsQuality = PhotoFormatIndex == 0 || PhotoFormatIndex == 1 || PhotoFormatIndex == 3;
            // Скрыто, если включен Lossless для WebP
            return (formatSupportsQuality && !(PhotoFormatIndex == 3 && IsWebpLossless)) 
                ? Microsoft.UI.Xaml.Visibility.Visible 
                : Microsoft.UI.Xaml.Visibility.Collapsed;
        }
    }

    public Microsoft.UI.Xaml.Visibility IsWebpLosslessVisible => 
        PhotoFormatIndex == 3 ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Флаг, указывающий, выполняется ли конвертация в данный момент.
    /// </summary>
    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(StartConversionCommand))]
    [NotifyCanExecuteChangedFor(nameof(CancelConversionCommand))]
    [NotifyPropertyChangedFor(nameof(StartButtonVisibility))]
    [NotifyPropertyChangedFor(nameof(CancelButtonVisibility))]
    private bool _isConverting;

    /// <summary>
    /// Флаг, указывающий, что конвертация завершена и требуется очистка файлов перед новым запуском.
    /// </summary>
    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(StartConversionCommand))]
    private bool _isConversionFinished;

    [ObservableProperty]
    private int _categoryIndex = 0;

    [ObservableProperty]
    private bool _isVideoCategoryEnabled = true;

    [ObservableProperty]
    private bool _isAudioCategoryEnabled = true;

    [ObservableProperty]
    private bool _isDocumentCategoryEnabled = true;

    [ObservableProperty]
    private bool _isPhotoCategoryEnabled = true;

    public Microsoft.UI.Xaml.Visibility StartButtonVisibility => IsConverting ? Microsoft.UI.Xaml.Visibility.Collapsed : Microsoft.UI.Xaml.Visibility.Visible;
    public Microsoft.UI.Xaml.Visibility CancelButtonVisibility => IsConverting ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;



    /// <summary>
    /// Очередь диспетчера для обновления UI из фоновых потоков.
    /// </summary>
    private readonly Microsoft.UI.Dispatching.DispatcherQueue _dispatcherQueue;

    /// <summary>
    /// Журнал логов для отображения в UI.
    /// </summary>
    public System.Collections.ObjectModel.ObservableCollection<LogMessageItem> Logs { get; } = new();

    /// <summary>
    /// Инициализирует экземпляр <see cref="ConverterViewModel"/> с внедрением зависимостей.
    /// </summary>
    public ConverterViewModel(
        AudioConversionService audioConversionService,
        VideoConversionService videoConversionService,
        ImageConversionService imageConversionService,
        DocumentConversionService documentConversionService,
        ISettingsService settingsService,
        Leo.IncForge.Core.Abstractions.ITaskbarProgressService? taskbarProgressService = null,
        ILogger<ConverterViewModel>? logger = null,
        Leo.IncForge.Core.Abstractions.ILogService? logService = null,
        IStatisticsService? statisticsService = null)
    {
        _audioConversionService = audioConversionService;
        _videoConversionService = videoConversionService;
        _imageConversionService = imageConversionService;
        _documentConversionService = documentConversionService;
        _settingsService = settingsService;
        _taskbarProgressService = taskbarProgressService;
        _logger = logger;
        _statisticsService = statisticsService;
        _dispatcherQueue = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread();

        if (_settingsService != null)
        {
            _videoFormatIndex = _settingsService.VideoFormatIndex;
            _videoAudioCopyIndex = _settingsService.VideoAudioCopyIndex;
            _audioFormatIndex = _settingsService.AudioFormatIndex;
            _qaacQualityIndex = _settingsService.QaacQualityIndex;
            _documentFormatIndex = _settingsService.DocumentFormatIndex;
            _photoFormatIndex = _settingsService.PhotoFormatIndex;
            _photoQualityIndex = _settingsService.PhotoQualityIndex;
            _isWebpLossless = _settingsService.IsWebpLossless;
        }

        if (logService != null)
        {
            logService.LogReceived += OnLogReceived;
        }
    }

    private void OnLogReceived(Leo.IncForge.Core.Abstractions.LogMessage log)
    {
        if (Logs.Count >= MaxLogEntries)
        {
            return;
        }

        _dispatcherQueue?.TryEnqueue(() =>
        {
            Logs.Add(new LogMessageItem
            {
                FormattedTimestamp = log.FormattedTimestamp,
                Level = log.Level,
                Message = log.Message
            });

            if (Logs.Count > MaxLogEntries)
            {
                Logs.RemoveAt(0);
            }
        });
    }

    /// <summary>
    /// Максимальное количество записей в журнале интерфейса.
    /// </summary>
    private const int MaxLogEntries = 1000;

    /// <summary>
    /// Добавляет запись в журнал интерфейса из обработчика элемента управления.
    /// </summary>
    /// <param name="level">Уровень сообщения.</param>
    /// <param name="message">Текст сообщения.</param>
    public void AddLogLine(string level, string message)
    {
        OnLogReceived(new Leo.IncForge.Core.Abstractions.LogMessage
        {
            Timestamp = DateTime.Now,
            Level = level,
            Message = message
        });
    }

    /// <summary>
    /// Добавляет новые файлы в очередь.
    /// </summary>
    public void AddFiles(IEnumerable<string> filePaths)
    {
        if (IsConverting) return;
        IsConversionFinished = false;

        foreach (string path in filePaths)
        {
            if (Files.Any(f => f.FilePath.Equals(path, StringComparison.OrdinalIgnoreCase)))
            {
                continue; // Игнорируем дубликаты
            }

            var item = new ConversionFileItem(path) { Index = Files.Count + 1 };
            Files.Add(item);
        }

        HasFiles = Files.Count > 0;

        if (HasFiles && string.IsNullOrWhiteSpace(TargetDirectory))
        {
            // Берем директорию первого файла
            TargetDirectory = System.IO.Path.GetDirectoryName(Files.First().FilePath) ?? string.Empty;
        }

        UpdateStatistics();
        UpdateCategoryAvailability();
        StatusText = "Ожидание запуска";
        StartConversionCommand.NotifyCanExecuteChanged();
    }

    /// <summary>
    /// Запускает процесс конвертации всех файлов в очереди.
    /// </summary>
    [RelayCommand(CanExecute = nameof(CanStartConversion))]
    private async Task StartConversionAsync()
    {
        await ConvertInternalAsync(Files);
    }

    /// <summary>
    /// Запускает конвертацию только для одного выбранного файла.
    /// </summary>
    public async Task StartSingleFileConversionAsync(ConversionFileItem file)
    {
        if (IsConverting) return;
        await ConvertInternalAsync(new[] { file });
    }

    private async Task ConvertInternalAsync(IEnumerable<ConversionFileItem> filesToProcess)
    {
        List<ConversionFileItem> targetFiles = filesToProcess.ToList();

        if (targetFiles.Count == 0 || !CanStartWork())
        {
            return;
        }

        BeginConversionSession();

        Stopwatch stopwatch = Stopwatch.StartNew();

        // Построение заданий и их выполнение находятся внутри try:
        // любая ошибка подготовки освобождает состояние IsConverting
        // и не оставляет интерфейс в режиме несуществующей операции.
        try
        {
            ConversionPlan plan = BuildConversionPlan(targetFiles);
            ReportMissingFiles(plan.MissingFiles);

            if (plan.TotalJobs == 0)
            {
                StatusText = "Нет файлов для обработки";
                CurrentFileTitle = string.Empty;
                return;
            }

            _cancellationTokenSource = new CancellationTokenSource();

            List<ConversionResult> results = await ExecutePlanAsync(plan, stopwatch);

            FinishConversionSession(plan, results, stopwatch);
        }
        catch (OperationCanceledException)
        {
            _logger?.LogInformation("Конвертация отменена пользователем.");
            ReportCanceled();
        }
        catch (TimeoutException ex)
        {
            _logger?.LogError(ex, "Превышено время выполнения конвертации.");
            ReportTimeout();
        }
        catch (Exception ex)
        {
            _logger?.LogError(ex, "Произошла критическая ошибка во время конвертации файлов.");
            ReportUnexpectedFailure();
        }
        finally
        {
            IsConverting = false;
            IsConversionFinished = true;
            _taskbarProgressService?.Reset();

            _cancellationTokenSource?.Dispose();
            _cancellationTokenSource = null;
        }
    }

    /// <summary>
    /// Проверяет, что для запуска достаточно данных.
    /// Без папки назначения задания завершались бы ошибкой по одному,
    /// не объясняя пользователю причину.
    /// </summary>
    private bool CanStartWork()
    {
        if (!string.IsNullOrWhiteSpace(TargetDirectory))
        {
            return true;
        }

        StatusText = "Не выбрана папка для сохранения результатов";
        return false;
    }

    /// <summary>
    /// Отображает состояние превышения времени выполнения.
    /// </summary>
    private void ReportTimeout()
    {
        StatusText = "Превышено время выполнения операции";
    }

    /// <summary>
    /// Отображает состояние непредвиденной ошибки.
    /// </summary>
    private void ReportUnexpectedFailure()
    {
        StatusText = "Произошла непредвиденная ошибка";
        _taskbarProgressService?.SetProgressState(TaskbarProgressState.Error);
    }

    /// <summary>
    /// Переводит интерфейс в состояние выполняемой операции.
    /// </summary>
    private void BeginConversionSession()
    {
        IsConverting = true;
        StatusText = "Подготовка к конвертации...";
        CurrentFileTitle = "Подготовка...";
        ProgressValue = 0;
        SuccessCount = 0;
        ErrorCount = 0;
        EstimatedTimeText = "--";
        FailedFiles.Clear();
    }

    /// <summary>
    /// Отображает состояние отменённой операции.
    /// </summary>
    private void ReportCanceled()
    {
        StatusText = "Отменено";
        CurrentFileTitle = "Отменено пользователем";
        CurrentFileProgressText = string.Empty;
        ProgressValue = 0;
        _taskbarProgressService?.Reset();
    }

    /// <summary>
    /// Выполняет планируемые задания по типам файлов, накапливая результаты.
    /// </summary>
    private async Task<List<ConversionResult>> ExecutePlanAsync(
        ConversionPlan plan,
        Stopwatch stopwatch)
    {
        var results = new List<ConversionResult>(plan.TotalJobs);
        CancellationToken token = _cancellationTokenSource!.Token;

        int completed = 0;

        results.AddRange(await RunVideoBatchAsync(plan, completed, token, stopwatch));
        completed += plan.VideoJobs.Count;

        results.AddRange(await RunAudioBatchAsync(plan, completed, token, stopwatch));
        completed += plan.AudioJobs.Count;

        results.AddRange(await RunImageBatchAsync(plan, completed, token, stopwatch));
        completed += plan.ImageJobs.Count;

        results.AddRange(await RunDocumentBatchAsync(plan, completed, token, stopwatch));

        return results;
    }

    /// <summary>
    /// Выполняет задания для видеофайлов.
    /// </summary>
    private Task<IReadOnlyList<ConversionResult>> RunVideoBatchAsync(
        ConversionPlan plan,
        int completed,
        CancellationToken token,
        Stopwatch stopwatch)
    {
        return plan.VideoJobs.Count == 0 || _videoConversionService is null
            ? Task.FromResult<IReadOnlyList<ConversionResult>>([])
            : _videoConversionService.ConvertAsync(
                plan.VideoJobs,
                CreateProgress(completed, plan.TotalJobs, stopwatch),
                token);
    }

    /// <summary>
    /// Выполняет задания для аудиофайлов.
    /// </summary>
    private Task<IReadOnlyList<ConversionResult>> RunAudioBatchAsync(
        ConversionPlan plan,
        int completed,
        CancellationToken token,
        Stopwatch stopwatch)
    {
        return plan.AudioJobs.Count == 0 || _audioConversionService is null
            ? Task.FromResult<IReadOnlyList<ConversionResult>>([])
            : _audioConversionService.ConvertAsync(
                plan.AudioJobs,
                CreateProgress(completed, plan.TotalJobs, stopwatch),
                token);
    }

    /// <summary>
    /// Выполняет задания для изображений.
    /// </summary>
    private Task<IReadOnlyList<ConversionResult>> RunImageBatchAsync(
        ConversionPlan plan,
        int completed,
        CancellationToken token,
        Stopwatch stopwatch)
    {
        return plan.ImageJobs.Count == 0 || _imageConversionService is null
            ? Task.FromResult<IReadOnlyList<ConversionResult>>([])
            : _imageConversionService.ConvertAsync(
                plan.ImageJobs,
                CreateProgress(completed, plan.TotalJobs, stopwatch),
                token);
    }

    /// <summary>
    /// Выполняет задания для документов.
    /// </summary>
    private Task<IReadOnlyList<ConversionResult>> RunDocumentBatchAsync(
        ConversionPlan plan,
        int completed,
        CancellationToken token,
        Stopwatch stopwatch)
    {
        return plan.DocumentJobs.Count == 0 || _documentConversionService is null
            ? Task.FromResult<IReadOnlyList<ConversionResult>>([])
            : _documentConversionService.ConvertAsync(
                plan.DocumentJobs,
                CreateProgress(completed, plan.TotalJobs, stopwatch),
                token);
    }

    /// <summary>
    /// Создаёт источник прогресса для группы заданий.
    /// </summary>
    /// <remarks>
    /// Число уже завершённых заданий передаётся значением, а не ссылкой:
    /// иначе асинхронная доставка отчётов вычисляла бы прогресс
    /// по устаревшему состоянию счётчика.
    /// </remarks>
    private IProgress<ConversionProgress> CreateProgress(int completedBefore, int totalJobs, Stopwatch stopwatch)
    {
        StatusText = "Конвертация...";
        OverallProgressText = $"{completedBefore} / {totalJobs} (0.0%)";

        return new Progress<ConversionProgress>(report =>
        {
            int completed = completedBefore + report.CompletedJobs;

            double totalProgress = ((completed * 100.0) + report.PercentComplete) / totalJobs;
            totalProgress = Math.Clamp(totalProgress, 0, 100.0);

            ProgressValue = totalProgress;
            _taskbarProgressService?.SetProgressState(TaskbarProgressState.Normal);
            _taskbarProgressService?.SetProgressPercent(totalProgress);

            CurrentFileTitle = report.FileName;
            CurrentFileProgressText = $"{report.PercentComplete:F1}%";
            OverallProgressText = $"{Math.Min(completed, totalJobs)} / {totalJobs} ({totalProgress:F1}%)";

            UpdateEstimatedTime(totalProgress, stopwatch);
        });
    }

    /// <summary>
    /// Пересчитывает оценку оставшегося времени по факту выполнения.
    /// </summary>
    private void UpdateEstimatedTime(double totalProgress, Stopwatch stopwatch)
    {
        if (totalProgress <= 0)
        {
            return;
        }

        double elapsedSeconds = stopwatch.Elapsed.TotalSeconds;
        double estimatedTotalSeconds = (elapsedSeconds / totalProgress) * 100.0;
        double remainingSeconds = Math.Max(0, estimatedTotalSeconds - elapsedSeconds);

        EstimatedTimeText = TimeSpan.FromSeconds(remainingSeconds).ToString(@"hh\:mm\:ss");
    }

    /// <summary>
    /// Заполняет итоговое состояние интерфейса по результатам конвертации.
    /// </summary>
    private void FinishConversionSession(
        ConversionPlan plan,
        List<ConversionResult> results,
        Stopwatch stopwatch)
    {
        stopwatch.Stop();
        EstimatedTimeText = stopwatch.Elapsed.ToString(@"hh\:mm\:ss");

        CollectFailedFiles(results);

        SuccessCount = results.Count(result => result.IsSuccess);
        ErrorCount = results.Count(result => !result.IsSuccess) + plan.MissingFiles.Count;

        RegisterProcessedFiles(SuccessCount);

        StatusText = FailedFiles.Count > 0
            ? $"Завершено с ошибками ({ErrorCount})"
            : "Завершено";

        CurrentFileTitle = "Конвертация завершена";
        CurrentFileProgressText = string.Empty;
        OverallProgressText = $"{plan.TotalJobs} / {plan.TotalJobs} (100.0%)";
        ProgressValue = 100;
    }

    /// <summary>
    /// Переносит ошибки конвертации в список для пользователя:
    /// одного счётчика недостаточно, нужно знать, какой файл и почему не удался.
    /// </summary>
    private void CollectFailedFiles(IEnumerable<ConversionResult> results)
    {
        foreach (ConversionResult result in results)
        {
            if (result.IsSuccess)
            {
                continue;
            }

            FailedFiles.Add(new FailedFileInfo(
                ResolveInputPath(result),
                string.IsNullOrWhiteSpace(result.ErrorMessage)
                    ? "Неизвестная ошибка конвертации"
                    : result.ErrorMessage!));
        }
    }

    /// <summary>
    /// Учитывает обработанные файлы в статистике приложения.
    /// </summary>
    private void RegisterProcessedFiles(int count)
    {
        try
        {
            _statisticsService?.AddProcessedFiles(count);
        }
        catch (Exception ex)
        {
            _logger?.LogWarning(ex, "Не удалось учесть обработанные файлы в статистике.");
        }
    }

    /// <summary>
    /// Строит план конвертации: распределяет задания по типам файлов.
    /// </summary>
    private ConversionPlan BuildConversionPlan(IReadOnlyList<ConversionFileItem> targetFiles)
    {
        var plan = new ConversionPlan
        {
            SelectedVideoFormat = ResolveChoice(VideoFormats, VideoFormatIndex, "MKV"),
            SelectedAudioFormat = ResolveChoice(AudioFormats, AudioFormatIndex, "QAAC"),
            SelectedDocumentFormat = ResolveChoice(DocumentFormats, DocumentFormatIndex, "PDF"),
            SelectedPhotoFormat = ResolveChoice(PhotoFormats, PhotoFormatIndex, "JPG"),
            QaacQuality = ResolveChoice(QaacQualities, QaacQualityIndex, "VBR 127"),
            WavBitDepth = ResolveChoice(WavBitDepths, WavBitDepthIndex, "24-bit"),
            FlacCompression = ResolveChoice(FlacCompressions, FlacCompressionIndex, "8"),
            Bitrate = ResolveChoice(AudioBitrates, BitrateIndex, "256k"),
            PhotoQuality = ResolveChoice(PhotoQualities, PhotoQualityIndex, "70")
        };

        foreach (ConversionFileItem file in targetFiles)
        {
            AddJobForFile(plan, file);
        }

        return plan;
    }

    /// <summary>
    /// Определяет тип файла по расширению и добавляет соответствующее задание.
    /// </summary>
    private void AddJobForFile(ConversionPlan plan, ConversionFileItem file)
    {
        if (!System.IO.File.Exists(file.FilePath))
        {
            plan.MissingFiles.Add(file.FilePath);
            return;
        }

        string extension = System.IO.Path.GetExtension(file.FilePath).ToLowerInvariant();
        var settings = new Dictionary<string, string>();

        switch (extension)
        {
            case ".mp4" or ".mkv" or ".avi" or ".mov" or ".webm" or ".flv":
                settings["copyAudio"] = (VideoAudioCopyIndex == 0).ToString();
                plan.VideoJobs.Add(CreateJob(file.FilePath, plan.SelectedVideoFormat, settings));
                break;

            case ".jpg" or ".jpeg" or ".png" or ".webp" or ".avif"
                or ".bmp" or ".heic" or ".gif" or ".tiff":
                settings["PhotoQuality"] = plan.PhotoQuality;
                settings["IsWebpLossless"] = IsWebpLossless.ToString();
                plan.ImageJobs.Add(CreateJob(file.FilePath, plan.SelectedPhotoFormat, settings));
                break;

            case ".pdf" or ".docx" or ".doc" or ".txt" or ".rtf":
                plan.DocumentJobs.Add(CreateJob(file.FilePath, plan.SelectedDocumentFormat, settings));
                break;

            default:
                AddAudioJob(plan, file.FilePath, settings);
                break;
        }
    }

    /// <summary>
    /// Добавляет задание для аудиофайла с параметрами выбранного кодека.
    /// </summary>
    private void AddAudioJob(ConversionPlan plan, string filePath, Dictionary<string, string> settings)
    {
        settings["quality"] = plan.SelectedAudioFormat == "QAAC" ? plan.QaacQuality : "VBR 127";
        settings["bitrate"] = plan.Bitrate;
        settings["bitDepth"] = plan.WavBitDepth;
        settings["compression"] = plan.FlacCompression;

        plan.AudioJobs.Add(CreateJob(filePath, plan.SelectedAudioFormat, settings));
    }

    /// <summary>
    /// Создаёт задание на конвертацию.
    /// </summary>
    private ConversionJob CreateJob(string inputFilePath, string targetFormat, Dictionary<string, string> settings)
    {
        return ConversionJob.Create(
            inputFilePath: inputFilePath,
            outputDirectory: TargetDirectory,
            targetFormat: targetFormat,
            encoderSettings: settings);
    }

    /// <summary>
    /// Сообщает пользователю о файлах, исчезнувших с диска после добавления в очередь.
    /// </summary>
    private void ReportMissingFiles(IEnumerable<string> missingFiles)
    {
        foreach (string path in missingFiles)
        {
            FailedFiles.Add(new FailedFileInfo(path, "Файл не найден на диске"));
            _logger?.LogWarning("Файл очереди конвертации не найден: {Path}", path);
        }
    }

    /// <summary>
    /// План конвертации: задания по типам файлов и выбранные параметры кодеков.
    /// </summary>
    private sealed class ConversionPlan
    {
        public List<ConversionJob> VideoJobs { get; } = [];

        public List<ConversionJob> AudioJobs { get; } = [];

        public List<ConversionJob> ImageJobs { get; } = [];

        public List<ConversionJob> DocumentJobs { get; } = [];

        public List<string> MissingFiles { get; } = [];

        public string SelectedVideoFormat { get; set; } = "MKV";

        public string SelectedAudioFormat { get; set; } = "QAAC";

        public string SelectedDocumentFormat { get; set; } = "PDF";

        public string SelectedPhotoFormat { get; set; } = "JPG";

        public string QaacQuality { get; set; } = "VBR 127";

        public string WavBitDepth { get; set; } = "24-bit";

        public string FlacCompression { get; set; } = "8";

        public string Bitrate { get; set; } = "256k";

        public string PhotoQuality { get; set; } = "70";

        /// <summary>
        /// Общее количество заданий во всех группах.
        /// </summary>
        public int TotalJobs => VideoJobs.Count + AudioJobs.Count + ImageJobs.Count + DocumentJobs.Count;
    }

    /// <summary>
    /// Возвращает значение по индексу, подставляя значение по умолчанию
    /// при выходе за границы списка.
    /// </summary>
    private static string ResolveChoice(string[] options, int index, string fallback)
        => (uint)index < (uint)options.Length ? options[index] : fallback;

    /// <summary>
    /// Определяет исходный путь, соответствующий результату конвертации.
    /// </summary>
    private string ResolveInputPath(ConversionResult result)
    {
        string outputPath = result.OutputFilePath ?? string.Empty;

        if (!string.IsNullOrEmpty(outputPath) && TargetDirectory.Length > 0)
        {
            foreach (ConversionFileItem file in Files)
            {
                if (string.Equals(
                        Path.GetFileName(file.FilePath),
                        Path.GetFileName(outputPath),
                        StringComparison.OrdinalIgnoreCase))
                {
                    return file.FilePath;
                }
            }
        }

        return outputPath;
    }

    private bool CanStartConversion() => !IsConverting && !IsConversionFinished && Files.Count > 0;

    /// <summary>
    /// Отменяет текущий процесс конвертации.
    /// </summary>
    [RelayCommand(CanExecute = nameof(CanCancelConversion))]
    private void CancelConversion()
    {
        if (_cancellationTokenSource != null && !_cancellationTokenSource.IsCancellationRequested)
        {
            StatusText = "Отмена операции...";
            _cancellationTokenSource.Cancel();
        }
    }

    private bool CanCancelConversion() => IsConverting;

    /// <summary>
    /// Удаляет выбранный файл из очереди.
    /// </summary>
    [RelayCommand]
    private void RemoveFile(ConversionFileItem? item)
    {
        if (item == null || IsConverting) return;
        
        Files.Remove(item);
        ReindexFiles();
        UpdateFileState();
    }

    /// <summary>
    /// Очищает весь список файлов.
    /// </summary>
    [RelayCommand]
    private void ClearFiles()
    {
        if (IsConverting) return;
        
        Files.Clear();
        UpdateFileState();
    }

    private void ReindexFiles()
    {
        for (int i = 0; i < Files.Count; i++)
        {
            Files[i].Index = i + 1;
        }
    }

    private void UpdateFileState()
    {
        IsConversionFinished = false;
        HasFiles = Files.Count > 0;
        if (!HasFiles)
        {
            TargetDirectory = string.Empty;
            StatusText = "Ожидание";
            OverallProgressText = string.Empty;
            CurrentFileTitle = "Ожидание";
            CurrentFileProgressText = string.Empty;
            ProgressValue = 0;
            SuccessCount = 0;
            ErrorCount = 0;
            EstimatedTimeText = "--";
        }
        UpdateStatistics();
        UpdateCategoryAvailability();
        StartConversionCommand.NotifyCanExecuteChanged();
    }

    /// <summary>
    /// Обновляет текстовые свойства статистики (количество файлов и размер).
    /// </summary>
    public void UpdateStatistics()
    {
        TotalFilesText = $"0 / {Files.Count}";

        long totalBytes = Files.Sum(f => f.FileSize);
        TotalSizeText = $"0 МБ / {FormatSize(totalBytes)}";
    }

    /// <summary>
    /// Обновляет статистику на основе выбранных файлов.
    /// </summary>
    public void UpdateSelectionStatistics(System.Collections.Generic.IList<ConversionFileItem> selectedItems)
    {
        if (selectedItems == null || selectedItems.Count == 0)
        {
            UpdateStatistics();
            return;
        }

        TotalFilesText = $"{selectedItems.Count} / {Files.Count}";
        long selectedBytes = selectedItems.Sum(f => f.FileSize);
        long totalBytes = Files.Sum(f => f.FileSize);
        TotalSizeText = $"{FormatSize(selectedBytes)} / {FormatSize(totalBytes)}";
    }

    /// <summary>
    /// Форматирует размер в байтах в человекочитаемый вид (МБ, ГБ).
    /// </summary>
    private static string FormatSize(long bytes)
    {
        if (bytes == 0) return "0 МБ";
        
        double mb = bytes / 1048576.0;
        if (mb >= 1024)
        {
            return $"{mb / 1024.0:F2} ГБ";
        }
        
        return $"{mb:F1} МБ";
    }

    private void UpdateCategoryAvailability()
    {
        if (Files.Count == 0)
        {
            IsVideoCategoryEnabled = true;
            IsAudioCategoryEnabled = true;
            IsDocumentCategoryEnabled = true;
            IsPhotoCategoryEnabled = true;
            return;
        }

        bool hasVideo = false;
        bool hasAudio = false;
        bool hasDoc = false;
        bool hasImage = false;

        foreach (var file in Files)
        {
            string ext = System.IO.Path.GetExtension(file.FilePath).ToLowerInvariant();
            if (ext is ".mp4" or ".mkv" or ".avi" or ".mov" or ".webm" or ".flv") hasVideo = true;
            else if (ext is ".jpg" or ".jpeg" or ".png" or ".webp" or ".avif" or ".bmp" or ".heic" or ".gif" or ".tiff") hasImage = true;
            else if (ext is ".pdf" or ".docx" or ".doc" or ".txt" or ".rtf") hasDoc = true;
            else hasAudio = true; 
        }

        IsVideoCategoryEnabled = hasVideo;
        IsAudioCategoryEnabled = hasAudio;
        IsDocumentCategoryEnabled = hasDoc;
        IsPhotoCategoryEnabled = hasImage;

        bool currentEnabled = CategoryIndex switch
        {
            0 => hasVideo,
            1 => hasAudio,
            2 => hasDoc,
            3 => hasImage,
            _ => false
        };

        if (!currentEnabled && Files.Count > 0)
        {
            string firstExt = System.IO.Path.GetExtension(Files.First().FilePath).ToLowerInvariant();
            if (firstExt is ".mp4" or ".mkv" or ".avi" or ".mov" or ".webm" or ".flv") CategoryIndex = 0;
            else if (firstExt is ".pdf" or ".docx" or ".doc" or ".txt" or ".rtf") CategoryIndex = 2;
            else if (firstExt is ".jpg" or ".jpeg" or ".png" or ".webp" or ".avif" or ".bmp" or ".heic" or ".gif" or ".tiff") CategoryIndex = 3;
            else CategoryIndex = 1;
        }
    }

    partial void OnTargetDirectoryChanged(string value) => ResetConversionState();
    
    partial void OnVideoFormatIndexChanged(int value) 
    {
        if (_settingsService != null) { _settingsService.VideoFormatIndex = value; _settingsService.Save(); }
        ResetConversionState();
    }
    
    partial void OnVideoAudioCopyIndexChanged(int value)
    {
        if (_settingsService != null) { _settingsService.VideoAudioCopyIndex = value; _settingsService.Save(); }
        ResetConversionState();
    }
    
    partial void OnAudioFormatIndexChanged(int value)
    {
        if (_settingsService != null) { _settingsService.AudioFormatIndex = value; _settingsService.Save(); }
        ResetConversionState();
    }
    
    partial void OnQaacQualityIndexChanged(int value)
    {
        if (_settingsService != null) { _settingsService.QaacQualityIndex = value; _settingsService.Save(); }
        ResetConversionState();
    }
    
    partial void OnDocumentFormatIndexChanged(int value)
    {
        if (_settingsService != null) { _settingsService.DocumentFormatIndex = value; _settingsService.Save(); }
        ResetConversionState();
    }
    
    partial void OnPhotoFormatIndexChanged(int value)
    {
        if (_settingsService != null) { _settingsService.PhotoFormatIndex = value; _settingsService.Save(); }
        ResetConversionState();
    }
    
    partial void OnPhotoQualityIndexChanged(int value)
    {
        if (_settingsService != null) { _settingsService.PhotoQualityIndex = value; _settingsService.Save(); }
        ResetConversionState();
    }
    
    partial void OnIsWebpLosslessChanged(bool value)
    {
        if (_settingsService != null) { _settingsService.IsWebpLossless = value; _settingsService.Save(); }
        ResetConversionState();
    }

    private void ResetConversionState()
    {
        if (IsConversionFinished)
        {
            IsConversionFinished = false;
            StartConversionCommand.NotifyCanExecuteChanged();
            StatusText = "Ожидание запуска";
        }
    }
}

/// <summary>
/// Представляет строку лога для отображения в UI.
/// </summary>
public class LogMessageItem
{
    public string FormattedTimestamp { get; set; } = string.Empty;
    public string Level { get; set; } = string.Empty;
    public string Message { get; set; } = string.Empty;
}
