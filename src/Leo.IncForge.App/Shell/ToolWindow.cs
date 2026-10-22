using System;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Leo.IncForge.App.Services;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// Окно для отображения отделенного инструмента (вкладки).
/// Создает компактный интерфейс с кастомной областью перетаскивания
/// и кнопкой возврата в главное окно.
/// </summary>
public sealed class ToolWindow : Window
{
    private readonly TabInfo _tabInfo;
    private readonly TabView _tabView;
    private readonly Frame _contentFrame;

    /// <summary>
    /// Инициализирует окно отделенного инструмента.
    /// </summary>
    /// <param name="tabInfo">Данные переносимой вкладки.</param>
    public ToolWindow(TabInfo tabInfo)
    {
        _tabInfo = tabInfo;

        Grid rootGrid = new()
        {
            Background = new SolidColorBrush(Windows.UI.Color.FromArgb(0, 0, 0, 0))
        };

        rootGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(48) });
        rootGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

        Grid titleBarGrid = new()
        {
            Height = 48,
            VerticalAlignment = VerticalAlignment.Stretch,
            HorizontalAlignment = HorizontalAlignment.Stretch
        };
        Grid.SetRow(titleBarGrid, 0);

        Grid dragRegion = new()
        {
            Background = new SolidColorBrush(Windows.UI.Color.FromArgb(0, 0, 0, 0)),
            MinWidth = 188,
            HorizontalAlignment = HorizontalAlignment.Stretch
        };
        dragRegion.Children.Add(new Border
        {
            Width = 140,
            HorizontalAlignment = HorizontalAlignment.Right
        });

        _tabView = new TabView
        {
            VerticalAlignment = VerticalAlignment.Stretch,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            IsAddTabButtonVisible = false,
            CanReorderTabs = false,
            TabStripHeader = CreateHeaderBrand(),
            TabStripFooter = dragRegion
        };

        _tabView.TabCloseRequested += (s, e) => Close();
        _tabView.SelectionChanged += OnTabSelectionChanged;

        titleBarGrid.Children.Add(_tabView);
        rootGrid.Children.Add(titleBarGrid);

        _contentFrame = new Frame();
        Grid.SetRow(_contentFrame, 1);
        rootGrid.Children.Add(_contentFrame);

        Content = rootGrid;

        ConfigureWindowAppearance();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(dragRegion);

        InitializeTab();

        Closed += OnWindowClosed;
    }

    private static StackPanel CreateHeaderBrand()
    {
        string appName = App.Current.Services.GetService<ISettingsService>()?.AppName 
            ?? SettingsService.DefaultAppName;

        StackPanel header = new()
        {
            Orientation = Orientation.Horizontal,
            Spacing = 10,
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(16, 0, 12, 0)
        };

        header.Children.Add(new FontIcon
        {
            Glyph = "\xE950",
            FontSize = 16,
            Foreground = (Brush)Application.Current.Resources["VideoAccentBrush"]
        });

        header.Children.Add(new TextBlock
        {
            Text = appName,
            FontSize = 12,
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            // Цвет текста наследуется от темы окна: явное значение зафиксировало
            // бы его на момент создания окна и сломало бы светлую тему.
            VerticalAlignment = VerticalAlignment.Center
        });

        return header;
    }

    private void ConfigureWindowAppearance()
    {
        string appName = App.Current.Services.GetService<ISettingsService>()?.AppName 
            ?? SettingsService.DefaultAppName;

        App.Current.ApplyAppearanceToWindow(this);
        Title = $"{appName} - {_tabInfo.Header}";

        AppWindow appWindow = AppWindow;
        appWindow.Resize(new Windows.Graphics.SizeInt32(1000, 700));

        if (appWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.IsResizable = true;
            presenter.IsMaximizable = true;
        }
    }

    private void InitializeTab()
    {
        MenuFlyout flyout = new();

        MenuFlyoutItem closeItem = new() { Text = "Закрыть" };
        closeItem.Click += (s, e) => Close();

        MenuFlyoutItem returnItem = new() { Text = "Вернуть в главное окно" };
        returnItem.Click += (s, e) => ReturnTabToMainWindow();

        flyout.Items.Add(closeItem);
        flyout.Items.Add(returnItem);

        TabViewItem tabItem = new()
        {
            Header = _tabInfo.Header,
            IconSource = new FontIconSource { Glyph = _tabInfo.IconGlyph },
            Tag = _tabInfo,
            IsClosable = true,
            ContextFlyout = flyout
        };

        _tabView.TabItems.Add(tabItem);
        _tabView.SelectedItem = tabItem;
    }

    private void ReturnTabToMainWindow()
    {
        _contentFrame.Content = null;

        var navService = App.Current.Services.GetService<INavigationService>();
        navService?.RestoreTab(_tabInfo);

        Close();
    }

    private void OnTabSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_tabView.SelectedItem is TabViewItem selectedItem && selectedItem.Tag is TabInfo tabInfo)
        {
            // Отсоединяем страницу от предыдущего родителя, если она ещё привязана
            if (tabInfo.PageInstance?.Parent is Frame parentFrame && !ReferenceEquals(parentFrame, _contentFrame))
            {
                parentFrame.Content = null;
            }

            _contentFrame.Content = tabInfo.PageInstance;
        }
    }

    private void OnWindowClosed(object sender, WindowEventArgs args)
    {
        _contentFrame.Content = null;
    }
}
