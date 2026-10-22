using System;
using System.IO;
using System.Text;
using System.Threading.Tasks;

using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Microsoft.UI.Input;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.Graphics;

using Leo.IncForge.App.Services;
using Leo.IncForge.App.Shell;
using Leo.IncForge.Core.Abstractions;

namespace Leo.IncForge.App;

/// <summary>
/// Основной класс приложения, управляющий жизненным циклом,
/// конфигурацией окна и глобальной обработкой ошибок.
/// </summary>
public partial class App : Application
{
    /// <summary>
    /// Имя файла журнала аварийных ситуаций.
    /// </summary>
    private const string CrashLogName = "crash.log";

    /// <summary>
    /// Кодировка журнала сведений о сбое: UTF-8 без маркера порядка байтов.
    /// Файл открывается сторонними средствами анализа, поэтому маркер не нужен.
    /// </summary>
    private static readonly UTF8Encoding Utf8WithoutBom = new(encoderShouldEmitUTF8Identifier: false);

    /// <summary>
    /// Максимальное количество сохраняемых файлов аварийных ситуаций.
    /// </summary>
    private const int CrashLogHistorySize = 3;

    /// <summary>
    /// Базовая ширина окна в логических пикселях.
    /// </summary>
    private const int BaseWindowWidth = 1200;

    /// <summary>
    /// Базовая высота окна в логических пикселях.
    /// </summary>
    private const int BaseWindowHeight = 805;

    /// <summary>
    /// Минимальная ширина окна, ниже которой компоновка интерфейса разрушается.
    /// </summary>
    private const int MinWindowWidth = 850;

    /// <summary>
    /// Минимальная высота окна.
    /// </summary>
    private const int MinWindowHeight = 550;

    /// <summary>
    /// Глобальный провайдер сервисов (DI Container).
    /// </summary>
    public IServiceProvider Services { get; }

    /// <summary>
    /// Текущий экземпляр приложения.
    /// </summary>
    public new static App Current => (App)Application.Current;

    /// <summary>
    /// Ссылка на главное окно приложения.
    /// </summary>
    private Window _window = null!;

    /// <summary>
    /// Публичный доступ к главному окну для диалогов выбора файлов.
    /// </summary>
    public Window MainWindow => _window;

    /// <summary>
    /// Текущий индекс выбранного фона окна (Mica/Acrylic).
    /// </summary>
    public int CurrentBackdropIndex { get; private set; }

    /// <summary>
    /// Журнал событий приложения.
    /// Инициализируется сразу после сборки контейнера зависимостей.
    /// </summary>
    private readonly ILogger<App> _logger;

    /// <summary>
    /// Идентификатор процесса приложения.
    /// </summary>
    public static int ProcessId { get; } = Environment.ProcessId;

    /// <summary>
    /// Инициализирует приложение, регистрирует зависимости и обработчики ошибок.
    /// </summary>
    public App()
    {
        // Регистрация зависимостей выполняется до InitializeComponent,
        // чтобы сервисы могли обращаться к ресурсам приложения.
        Services = ConfigureServices();
        _logger = Services.GetRequiredService<ILogger<App>>();

        InitializeComponent();

        UnhandledException += OnUnhandledException;
    }

    /// <summary>
    /// Настраивает коллекцию сервисов для внедрения зависимостей.
    /// </summary>
    private static IServiceProvider ConfigureServices()
    {
        ServiceCollection services = new();

        AddInfrastructureServices(services);
        AddApplicationServices(services);
        AddLoggingServices(services);
        AddViewModels(services);

        // Проверка регистраций выполняется при запуске: ошибка в списке
        // зависимостей обнаружиется сразу, а не при первом обращении.
        return services.BuildServiceProvider(new ServiceProviderOptions
        {
            ValidateOnBuild = true,
            ValidateScopes = true
        });
    }

    /// <summary>
    /// Регистрирует инфраструктурные сервисы: поиск бинарных инструментов,
    /// запуск процессов, кодировщики и сервисы предметной области.
    /// </summary>
    private static void AddInfrastructureServices(ServiceCollection services)
    {
        services.AddSingleton<IProcessRunner, ProcessRunner>();
        services.AddSingleton<IBinaryLocator, BinaryLocator>();

        services.AddSingleton<IAudioEncoder, FfmpegEncoder>();
        services.AddSingleton<IAudioEncoder, QaacEncoder>();
        services.AddSingleton<IVideoEncoder, FfmpegVideoEncoder>();
        services.AddSingleton<IImageEncoder, ImageMagickEncoder>();
        services.AddSingleton<IDocumentEncoder, LibreOfficeEncoder>();

        services.AddSingleton<AudioConversionService>();
        services.AddSingleton<VideoConversionService>();
        services.AddSingleton<ImageConversionService>();
        services.AddSingleton<DocumentConversionService>();

        services.AddSingleton<IExtractionService, ExtractionService>();
        services.AddSingleton<IMediaInfoService, MediaInfoService>();
        services.AddSingleton<IYtdlpService, YtdlpService>();
        services.AddSingleton<ITaskbarProgressService, TaskbarProgressService>();
    }

    /// <summary>
    /// Регистрирует сервисы уровня приложения.
    /// </summary>
    private static void AddApplicationServices(ServiceCollection services)
    {
        services.AddSingleton<ILogService, LogService>();
        services.AddSingleton<IAppPaths, AppPaths>();
        services.AddSingleton<IStatisticsService, StatisticsService>();
        services.AddSingleton<ISettingsService, SettingsService>();
        services.AddSingleton<IAuthStorageService, AuthStorageService>();
        services.AddSingleton<NetrcFile>();
        services.AddSingleton<INavigationService, NavigationService>();
    }

    /// <summary>
    /// Настраивает журналирование приложения.
    /// </summary>
    private static void AddLoggingServices(ServiceCollection services)
    {
        services.AddLogging(builder =>
        {
            // Уровень Debug сохраняется для файла журнала, но в интерфейс
            // попадают только информационные сообщения и выше: иначе в журнал
            // на экране попадала каждая строка вывода ffmpeg.
            builder.SetMinimumLevel(LogLevel.Debug);

            builder.Services.AddSingleton<ILoggerProvider>(provider => new InMemoryLoggerProvider(
                provider.GetRequiredService<ILogService>(),
                LogLevel.Information));
        });
    }

    /// <summary>
    /// Регистрирует модели представления.
    /// Инструменты создаются transient, так как один и тот же инструмент
    /// может быть открыт в нескольких вкладках и отдельных окнах.
    /// </summary>
    private static void AddViewModels(ServiceCollection services)
    {
        // Общие инструменты
        services.AddTransient<HomeViewModel>();
        services.AddTransient<ConverterViewModel>();
        services.AddTransient<ExtractorViewModel>();
        services.AddTransient<DownloaderViewModel>();
        services.AddTransient<LogsViewModel>();
        services.AddTransient<MediaInfoViewModel>();
        services.AddSingleton<SettingsViewModel>();

        // Видео
        services.AddTransient<TranscoderViewModel>();
        services.AddTransient<MuxingViewModel>();

        // Аудио
        services.AddTransient<DownmixViewModel>();
        services.AddTransient<AudioTrimViewModel>();

        // Метаданные
        services.AddTransient<MetadataEditorViewModel>();
        services.AddTransient<MetadataClearViewModel>();

        // Изображения
        services.AddTransient<DebandViewModel>();
        services.AddTransient<ResizeViewModel>();

        // Документы
        services.AddTransient<PdfMasterViewModel>();
    }

    /// <summary>
    /// Вызывается при запуске приложения: создаёт главное окно,
    /// настраивает его внешний вид и открывает стартовую страницу.
    /// </summary>
    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        _window ??= new Window();

        if (_window.Content is not Frame rootFrame)
        {
            rootFrame = new Frame();
            rootFrame.NavigationFailed += OnNavigationFailed;

            // Глобальный обработчик Shift+колеса для горизонтальной прокрутки.
            // Страницы могут переопределить поведение, установив Handled.
            rootFrame.AddHandler(
                UIElement.PointerWheelChangedEvent,
                new Microsoft.UI.Xaml.Input.PointerEventHandler(OnGlobalPointerWheelChanged),
                handledEventsToo: true);

            _window.Content = rootFrame;
        }

        _window.Closed += OnMainWindowClosed;

        rootFrame.Navigate(typeof(MainPage), args.Arguments);

        ConfigureWindowAppearance();
        ConfigureWindowSize();

        _window.Activate();

        // Системный материал подложки применяется после активации окна:
        // до этого корневой визуальный объект ещё не создан, и фон остаётся
        // однотонным независимо от выбранного материала.
        ApplySystemBackdrop();

        // Обращения к дескриптору окна и области экрана выполняются после
        // активации: до неё соответствующие объекты ещё не созданы.
        PublishMainWindowHandle();
        ConfigureTaskbarProgressService();
        RestoreWindowPlacement(_window.AppWindow);
    }

    /// <summary>
    /// Настраивает визуальные параметры окна и применяет сохранённую тему.
    /// </summary>
    private void ConfigureWindowAppearance()
    {
        ISettingsService settings = Services.GetRequiredService<ISettingsService>();

        CurrentBackdropIndex = settings.SelectedBackdropIndex;
        ApplyTheme(settings.SelectedThemeIndex);

        _window.ExtendsContentIntoTitleBar = true;
        ApplyAppTitle();
    }


    /// <summary>
    /// Применяет сохранённый системный материал подложки окна.
    /// </summary>
    /// <remarks>
    /// Вызывается после активации окна: системный материал подкладывается под
    /// корневой визуальный объект, который создаётся только после показа окна.
    /// </remarks>
    private void ApplySystemBackdrop()
    {
        SetBackdrop(CurrentBackdropIndex);
    }

    /// <summary>
    /// Обновляет заголовок окна согласно сохранённому названию программы.
    /// </summary>
    /// <remarks>
    /// Вызывается при запуске и после смены названия в настройках,
    /// чтобы заголовок менялся сразу, без перезапуска.
    /// </remarks>
    public void ApplyAppTitle()
    {
        string name = Services.GetRequiredService<ISettingsService>().AppName;

        if (_window is not null && !string.IsNullOrWhiteSpace(name))
        {
            _window.Title = name;
        }
    }

    /// <summary>
    /// Устанавливает эффект заднего фона окна приложения по числовому индексу.
    /// </summary>
    /// <param name="index">
    /// 0 — Mica BaseAlt, 1 — Mica Base, 2 — Acrylic, 3 — без эффекта (однотонный фон).
    /// </param>
    public void SetBackdrop(int index)
    {
        if (_window is null)
        {
            return;
        }

        int resolved = Math.Clamp(index, 0, 3);

        CurrentBackdropIndex = resolved;
        _window.SystemBackdrop = CreateSystemBackdrop(resolved);
    }

    /// <summary>
    /// Создаёт системный материал подложки окна для указанного индекса.
    /// </summary>
    /// <param name="index">
    /// 0 — Mica BaseAlt, 1 — Mica Base, 2 — Acrylic, 3 — без эффектов.
    /// </param>
    /// <returns>Экземпляр системного материала либо <see langword="null"/> для режима без эффектов.</returns>
    private static Microsoft.UI.Xaml.Media.SystemBackdrop? CreateSystemBackdrop(int index)
    {
        return index switch
        {
            0 => new Microsoft.UI.Xaml.Media.MicaBackdrop
            {
                Kind = Microsoft.UI.Composition.SystemBackdrops.MicaKind.BaseAlt
            },
            1 => new Microsoft.UI.Xaml.Media.MicaBackdrop
            {
                Kind = Microsoft.UI.Composition.SystemBackdrops.MicaKind.Base
            },
            2 => new Microsoft.UI.Xaml.Media.DesktopAcrylicBackdrop(),
            _ => null
        };
    }

    /// <summary>
    /// Преобразует индекс темы оформления в значение темы элемента.
    /// </summary>
    /// <param name="themeIndex">0 — светлая, 1 — тёмная, 2 — как в системе.</param>
    private static ElementTheme ResolveElementTheme(int themeIndex)
    {
        return themeIndex switch
        {
            0 => ElementTheme.Light,
            1 => ElementTheme.Dark,
            _ => ElementTheme.Default
        };
    }

    /// <summary>
    /// Применяет выбранную пользователем тему оформления ко всему окну.
    /// </summary>
    /// <param name="themeIndex">0 — светлая, 1 — тёмная, 2 — как в системе.</param>
    public void ApplyTheme(int themeIndex)
    {
        if (_window is null)
        {
            return;
        }

        // Тема применяется к корневому элементу окна: Application не является
        // визуальным элементом и не имеет свойства RequestedTheme.
        if (_window.Content is FrameworkElement windowRoot)
        {
            windowRoot.RequestedTheme = ResolveElementTheme(themeIndex);
        }
    }

    /// <summary>
    /// Применяет текущий выбранный материал фона и тему оформления к дочернему окну программы.
    /// </summary>
    /// <param name="window">Окно для настройки визуального стиля.</param>
    public void ApplyAppearanceToWindow(Window window)
    {
        ISettingsService settings = Services.GetRequiredService<ISettingsService>();
        int index = Math.Clamp(settings.SelectedBackdropIndex, 0, 3);

        window.SystemBackdrop = CreateSystemBackdrop(index);

        if (window.Content is FrameworkElement content)
        {
            content.RequestedTheme = ResolveElementTheme(settings.SelectedThemeIndex);
        }
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    /// <summary>
    /// Задаёт размеры окна с учётом масштабирования операционной системы.
    /// </summary>
    private void ConfigureWindowSize()
    {
        AppWindow appWindow = _window.AppWindow;

        try
        {
            nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(_window);
            double scaleFactor = GetDpiForWindow(hwnd) / 96.0;

            appWindow.Resize(new SizeInt32(
                (int)(BaseWindowWidth * scaleFactor),
                (int)(BaseWindowHeight * scaleFactor)));
        }
        catch (Exception ex)
        {
            _logger.LogWarning(
                ex,
                "Не удалось определить масштаб окна. Применяется размер по умолчанию.");

            appWindow.Resize(new SizeInt32(BaseWindowWidth, BaseWindowHeight));
        }

        if (appWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.IsResizable = true;
            presenter.IsMaximizable = true;
        }
    }

    /// <summary>
    /// Восстанавливает сохранённые положение и размер окна, если они
    /// находятся в пределах доступной области экрана.
    /// </summary>
    private void RestoreWindowPlacement(AppWindow appWindow)
    {
        try
        {
            ISettingsService settings = Services.GetRequiredService<ISettingsService>();

            int savedWidth = settings.WindowWidth;
            int savedHeight = settings.WindowHeight;

            if (savedWidth < MinWindowWidth || savedHeight < MinWindowHeight)
            {
                return;
            }

            if (!IsPositionVisible(appWindow, settings.WindowX, settings.WindowY))
            {
                return;
            }

            appWindow.Resize(new SizeInt32(savedWidth, savedHeight));
            appWindow.Move(new PointInt32(settings.WindowX, settings.WindowY));
        }
        catch (Exception ex)
        {
            _logger.LogWarning(ex, "Не удалось восстановить положение и размер окна.");
        }
    }

    /// <summary>
    /// Определяет, находится ли точка в пределах рабочей области экрана,
    /// на которой было размещено окно в прошлый раз.
    /// </summary>
    private static bool IsPositionVisible(AppWindow appWindow, int x, int y)
    {
        DisplayArea area = DisplayArea.GetFromWindowId(appWindow.Id, DisplayAreaFallback.Nearest);
        RectInt32 workArea = area.WorkArea;

        return x >= workArea.X
            && y >= workArea.Y
            && x < workArea.X + workArea.Width
            && y < workArea.Y + workArea.Height;
    }

    /// <summary>
    /// Сохраняет положение и размер окна при закрытии.
    /// </summary>
    private void OnMainWindowClosed(object sender, WindowEventArgs args)
    {
        try
        {
            AppWindow appWindow = _window.AppWindow;
            ISettingsService settings = Services.GetRequiredService<ISettingsService>();

            settings.WindowWidth = appWindow.Size.Width;
            settings.WindowHeight = appWindow.Size.Height;
            settings.WindowX = appWindow.Position.X;
            settings.WindowY = appWindow.Position.Y;
            settings.Save();
        }
        catch (Exception ex)
        {
            _logger.LogWarning(ex, "Не удалось сохранить положение и размер окна.");
        }
        finally
        {
            Application.Current.Exit();
        }
    }

    /// <summary>
    /// Передаёт дескриптор окна сервису индикации в панели задач.
    /// </summary>
    private void ConfigureTaskbarProgressService()
    {
        try
        {
            nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(_window);

            Services.GetRequiredService<Leo.IncForge.Core.Abstractions.ITaskbarProgressService>()
                .AttachToWindow(hwnd);
        }
        catch (Exception ex)
        {
            _logger.LogWarning(ex, "Индикация прогресса на панели задач недоступна.");
        }
    }

    /// <summary>
    /// Публикует дескриптор окна в области приложения.
    /// </summary>
    private void PublishMainWindowHandle()
    {
        try
        {
            nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(_window);
            AppDomain.CurrentDomain.SetData("MainWindowHandle", hwnd);
        }
        catch (Exception ex)
        {
            _logger.LogWarning(ex, "Не удалось опубликовать дескриптор окна.");
        }
    }

    /// <summary>
    /// Обработчик ошибки навигации.
    /// Исключение здесь ушло бы наверх и завершало приложение целиком,
    /// поэтому сведения о сбое только записываются в журнал.
    /// </summary>
    private void OnNavigationFailed(object sender, NavigationFailedEventArgs e)
    {
        _logger.LogError(
            "Ошибка навигации на страницу {PageType}: {ErrorMessage}",
            e.SourcePageType?.FullName ?? "неизвестна",
            e.Exception?.Message ?? "описание отсутствует");
    }

    /// <summary>
    /// Глобальный перехватчик колеса мыши для горизонтальной прокрутки с Shift.
    /// </summary>
    private static void OnGlobalPointerWheelChanged(
        object sender,
        Microsoft.UI.Xaml.Input.PointerRoutedEventArgs e)
    {
        // Страницы могут обработать событие самостоятельно. Повторная обработка
        // приводила к двойной скорости горизонтальной прокрутки.
        if (e.Handled)
        {
            return;
        }

        PointerPointProperties properties = e.GetCurrentPoint(null).Properties;
        bool isShiftPressed = (e.KeyModifiers & Windows.System.VirtualKeyModifiers.Shift) != 0;

        if (!isShiftPressed || properties.IsHorizontalMouseWheel)
        {
            return;
        }

        DependencyObject? element = e.OriginalSource as DependencyObject;
        ScrollViewer? scrollViewer = null;

        while (element is not null)
        {
            if (element is ScrollViewer sv
                && sv.HorizontalScrollMode != ScrollMode.Disabled
                && sv.HorizontalScrollBarVisibility != ScrollBarVisibility.Disabled)
            {
                scrollViewer = sv;
                break;
            }

            element = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(element);
        }

        if (scrollViewer is null)
        {
            return;
        }

        scrollViewer.ChangeView(scrollViewer.HorizontalOffset - properties.MouseWheelDelta, null, null);
        e.Handled = true;
    }

    /// <summary>
    /// Глобальный обработчик необработанных исключений.
    /// Сохраняет сведения о сбое в журнал с ротацией и уведомляет пользователя.
    /// </summary>
    private void OnUnhandledException(object sender, Microsoft.UI.Xaml.UnhandledExceptionEventArgs e)
    {
        try
        {
            WriteCrashLog(e.Exception);
            _logger.LogError(e.Exception, "Необработанное исключение в интерфейсе.");
        }
        catch (Exception writeError)
        {
            // Обработчик необработанного исключения не должен порождать новое
            // исключение. Причина сохраняется в системном журнале трассировки.
            _logger.LogError(
                writeError,
                "Ошибка записи сведений о сбое аварийного журнала: {WriteError}",
                writeError.Message);
        }

        // Приложение продолжает работать: необработанная ошибка в одном
        // обработчике не должна уничтожать весь пользовательский сеанс.
        e.Handled = true;
    }

    /// <summary>
    /// Записывает сведения о сбое в файл журнала, сохраняя предыдущие записи.
    /// </summary>
    private static void WriteCrashLog(Exception exception)
    {
        string logsDirectory = Path.Combine(AppContext.BaseDirectory, "logs");
        Directory.CreateDirectory(logsDirectory);

        string crashPath = Path.Combine(logsDirectory, CrashLogName);

        // История сбоев сохраняется: единственный файл затирался при каждом
        // новом инциденте, из-за чего расследование становилось невозможным.
        for (int index = CrashLogHistorySize - 1; index >= 1; index--)
        {
            string source = Path.Combine(logsDirectory, $"{CrashLogName}.{index}");
            string destination = Path.Combine(logsDirectory, $"{CrashLogName}.{index + 1}");

            if (File.Exists(source))
            {
                File.Move(source, destination, overwrite: true);
            }
        }

        if (File.Exists(crashPath))
        {
            File.Move(crashPath, Path.Combine(logsDirectory, $"{CrashLogName}.1"), overwrite: true);
        }

        File.WriteAllText(crashPath, BuildCrashLogContent(exception), Utf8WithoutBom);
    }

    /// <summary>
    /// Формирует текст записи о сбое.
    /// </summary>
    private static string BuildCrashLogContent(Exception exception)
    {
        return $"Время: {DateTime.Now:yyyy-MM-dd HH:mm:ss}{Environment.NewLine}"
            + $"Процесс: {ProcessId}{Environment.NewLine}"
            + $"Ошибка: {exception}{Environment.NewLine}";
    }
}
