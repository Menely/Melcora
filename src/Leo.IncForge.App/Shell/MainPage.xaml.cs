using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;

using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

using Leo.IncForge.App.Services;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// Главная страница навигации приложения.
/// Управляет боковой панелью с меню инструментов, вкладками заголовка
/// и переключением представлений во внутреннем фрейме.
/// Реализует <see cref="INavigationHost"/> для сервиса навигации.
/// </summary>
public sealed partial class MainPage : Page, INavigationHost
{
    /// <summary>
    /// Глобальная ссылка для обратной совместимости.
    /// </summary>
    public static MainPage Current { get; private set; } = null!;

    private readonly ILogger<MainPage>? _logger;
    private readonly IStatisticsService? _statisticsService;
    private readonly ISettingsService? _settingsService;
    private readonly INavigationService _navigationService;
    private readonly MainPageInputHandler _inputHandler;

    private bool _isSyncingSelection;

    /// <summary>
    /// Менеджер управления вкладками и кэшированием страниц.
    /// </summary>
    public TabManager TabManager { get; } = new();

    /// <summary>
    /// Коллекция вкладок для привязки к TabView.TabItemsSource.
    /// </summary>
    public ObservableCollection<TabInfo> Tabs => TabManager.Tabs;

    public static readonly DependencyProperty AppNameProperty = DependencyProperty.Register(
        nameof(AppName),
        typeof(string),
        typeof(MainPage),
        new PropertyMetadata(SettingsService.DefaultAppName));

    public string? AppName
    {
        get => (string?)GetValue(AppNameProperty);
        private set => SetValue(AppNameProperty, value);
    }

    public MainPage()
    {
        _logger = App.Current.Services.GetService<ILogger<MainPage>>();
        _statisticsService = App.Current.Services.GetService<IStatisticsService>();
        _settingsService = App.Current.Services.GetService<ISettingsService>();
        _navigationService = App.Current.Services.GetRequiredService<INavigationService>();

        _navigationService.AttachHost(this);

        RefreshAppName();
        InitializeComponent();
        Current = this;

        _inputHandler = new MainPageInputHandler(
            TabManager,
            () => NavigateToTool("Home"),
            _logger);

        TabManager.ActiveTabChanged += OnActiveTabChanged;
        TabManager.TabClosed += OnTabClosed;

        AddHandler(UIElement.KeyDownEvent, new KeyEventHandler(OnGlobalKeyDown), true);
        AddHandler(UIElement.PointerPressedEvent, new PointerEventHandler(OnGlobalPointerPressed), true);
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        // Хост навигации восстанавливается и здесь: экземпляр страницы может
        // быть выгружен и загружен повторно, а без восстановления навигация
        // перестаёт работать.
        Current = this;
        _navigationService.AttachHost(this);
    }



    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        if (ReferenceEquals(Current, this))
        {
            Current = null!;
        }

        _navigationService.DetachHost(this);
        TabManager.ActiveTabChanged -= OnActiveTabChanged;
        TabManager.TabClosed -= OnTabClosed;
    }

    private void RefreshAppName()
    {
        AppName = _settingsService?.AppName ?? SettingsService.DefaultAppName;
    }

    private void OnActiveTabChanged(TabInfo? oldTab, TabInfo? newTab)
    {
        if (newTab?.PageInstance is not null)
        {
            // Страница не может принадлежать двум родителям одновременно
            if (newTab.PageInstance.Parent is Frame parentFrame && !ReferenceEquals(parentFrame, ContentFrame))
            {
                parentFrame.Content = null;
            }

            ContentFrame.Content = newTab.PageInstance;
            SyncSidebarSelection(newTab.Tag);
        }
        else
        {
            ContentFrame.Content = null;
        }

        if (AppTabView.SelectedItem != newTab)
        {
            AppTabView.SelectedItem = newTab;
        }
    }

    private void OnTabClosed(TabInfo closedTab)
    {
        if (ReferenceEquals(ContentFrame.Content, closedTab.PageInstance))
        {
            ContentFrame.Content = null;
        }
    }

    private void OnGlobalPointerPressed(object sender, PointerRoutedEventArgs e)
    {
        _inputHandler.HandlePointerPressed(this, e);
    }

    private async void OnGlobalKeyDown(object sender, KeyRoutedEventArgs e)
    {
        await _inputHandler.HandleKeyDownAsync(XamlRoot, e);
    }

    #region INavigationHost Implementation

    /// <inheritdoc/>
    public void NavigateTo(ToolDefinition tool)
    {
        RefreshAppName();
        RegisterToolLaunch(tool.Tag);
        TabManager.OpenTab(tool);
    }

    /// <inheritdoc/>
    public void OpenInSeparateWindow(ToolDefinition tool)
    {
        RegisterToolLaunch(tool.Tag);
        Page page = TabManager.GetOrCreatePage(tool.PageType);

        // Если страница открыта во вкладке главного окна, закрываем её
        foreach (TabInfo existing in TabManager.Tabs)
        {
            if (existing.PageType == tool.PageType)
            {
                TabManager.CloseTab(existing);
                break;
            }
        }

        if (ReferenceEquals(ContentFrame.Content, page))
        {
            ContentFrame.Content = null;
        }

        TabInfo tabInfo = new()
        {
            PageType = tool.PageType,
            Header = tool.Title,
            IconGlyph = tool.IconGlyph,
            Tag = tool.Tag,
            IsClosable = tool.IsClosable,
            PageInstance = page
        };

        ToolWindow window = new(tabInfo);
        window.Activate();
    }

    /// <inheritdoc/>
    public void RestoreTab(TabInfo tabInfo)
    {
        TabManager.RestoreTab(tabInfo);
    }

    /// <inheritdoc/>
    public void CloseTab(TabInfo tabInfo)
    {
        TabManager.CloseTab(tabInfo);
    }

    #endregion

    /// <summary>
    /// Переходит к инструменту по его уникальному строковому тегу.
    /// </summary>
    public void NavigateToTool(string menuTag)
    {
        _navigationService.NavigateToTool(menuTag);
    }

    /// <summary>
    /// Открывает инструмент в отдельном окне по тегу.
    /// </summary>
    public void OpenToolInSeparateWindow(string menuTag)
    {
        _navigationService.OpenToolInSeparateWindow(menuTag);
    }

    /// <summary>
    /// Перегрузка для совместимости: открывает страницу по типу и тегу.
    /// </summary>
    public void OpenToolInSeparateWindow(Type pageType, string menuTag)
    {
        ToolDefinition? def = ToolRegistry.FindByType(pageType) ?? ToolRegistry.FindByTag(menuTag);
        if (def is not null)
        {
            OpenInSeparateWindow(def);
        }
    }

    private void RegisterToolLaunch(string menuTag)
    {
        if (menuTag is "Home" or "Settings" or "GlobalLogs")
        {
            return;
        }

        try
        {
            _statisticsService?.RegisterToolLaunch();
        }
        catch (Exception ex)
        {
            _logger?.LogWarning(ex, "Ошибка учёта статистики запуска инструмента.");
        }
    }

    private void SyncSidebarSelection(string tag)
    {
        if (_isSyncingSelection)
        {
            return;
        }

        _isSyncingSelection = true;
        try
        {
            if (tag == "Settings")
            {
                NavView.SelectedItem = NavView.SettingsItem;
            }
            else
            {
                NavView.SelectedItem = FindMenuItemByTag(NavView.MenuItems, tag)
                    ?? FindMenuItemByTag(NavView.FooterMenuItems, tag);
            }
        }
        finally
        {
            _isSyncingSelection = false;
        }
    }

    #region NavigationView Event Handlers

    private void NavView_Loaded(object sender, RoutedEventArgs e)
    {
        NavigateToTool("Home");
        App.Current.MainWindow.SetTitleBar(CustomDragRegion);
    }

    private void NavView_SelectionChanged(
        NavigationView sender,
        NavigationViewSelectionChangedEventArgs args)
    {
        if (_isSyncingSelection)
        {
            return;
        }

        if (args.IsSettingsSelected)
        {
            NavigateToTool("Settings");
            return;
        }

        if (args.SelectedItemContainer is NavigationViewItem item && item.Tag?.ToString() is string tag)
        {
            NavigateToTool(tag);
        }
    }

    private static NavigationViewItem? FindMenuItemByTag(IList<object> items, string tag)
    {
        foreach (object obj in items)
        {
            if (obj is NavigationViewItem item)
            {
                if (item.Tag?.ToString() == tag)
                {
                    return item;
                }

                NavigationViewItem? child = FindMenuItemByTag(item.MenuItems, tag);
                if (child is not null)
                {
                    return child;
                }
            }
        }

        return null;
    }

    #endregion
}
