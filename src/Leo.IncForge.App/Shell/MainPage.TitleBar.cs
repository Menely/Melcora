using System;
using System.Runtime.InteropServices;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// Частичный класс главной страницы: обработка заголовка окна, перетаскивания и вкладок TabView.
/// </summary>
public sealed partial class MainPage
{
    private const int WmNclButtonDown = 0x00A1;
    private const int HtCaption = 0x0002;

    [DllImport("user32.dll")]
    private static extern bool ReleaseCapture();

    [DllImport("user32.dll", EntryPoint = "SendMessageW")]
    private static extern nint SendMessage(nint hWnd, int msg, nint wParam, nint lParam);

    /// <summary>
    /// Мгновенно переключает вкладку при нажатии левой кнопки мыши,
    /// исключая случайный запуск drag-режима или задержку ожидания отпускания.
    /// </summary>
    private void TabViewItem_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        var point = e.GetCurrentPoint(sender as UIElement);
        if (!point.Properties.IsLeftButtonPressed)
        {
            return;
        }

        // Если клик пришелся на крестик закрытия, отдаем обработку встроенной кнопке TabViewItem
        if (e.OriginalSource is DependencyObject depObj && IsCloseButtonOrChild(depObj))
        {
            return;
        }

        TabInfo? tabInfo = (sender as FrameworkElement)?.DataContext as TabInfo
            ?? (sender as TabViewItem)?.Tag as TabInfo;

        if (tabInfo is not null && !ReferenceEquals(TabManager.SelectedTab, tabInfo))
        {
            TabManager.SetActiveTab(tabInfo);
        }
    }

    /// <summary>
    /// Проверяет, является ли исходный элемент кнопкой закрытия вкладки или её дочерним объектом.
    /// </summary>
    private static bool IsCloseButtonOrChild(DependencyObject? element)
    {
        while (element is not null)
        {
            if (element is Button)
            {
                return true;
            }

            element = VisualTreeHelper.GetParent(element);
        }

        return false;
    }

    /// <summary>
    /// Обрабатывает нажатие мыши на левой области заголовка для нативного перетаскивания окна.
    /// </summary>
    private void TitleBarHeaderArea_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        var point = e.GetCurrentPoint(sender as UIElement);
        if (!point.Properties.IsLeftButtonPressed)
        {
            return;
        }

        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(App.Current.MainWindow);
        if (hwnd != 0)
        {
            ReleaseCapture();
            SendMessage(hwnd, WmNclButtonDown, HtCaption, 0);
        }
    }

    /// <summary>
    /// Обрабатывает двойной щелчок по левой области заголовка для разворачивания/восстановления окна.
    /// </summary>
    private void TitleBarHeaderArea_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        ToggleWindowMaximize();
    }

    /// <summary>
    /// Переключает состояние максимизации главного окна приложения.
    /// </summary>
    private static void ToggleWindowMaximize()
    {
        var appWindow = App.Current.MainWindow.AppWindow;
        if (appWindow.Presenter is OverlappedPresenter presenter)
        {
            if (presenter.State == OverlappedPresenterState.Maximized)
            {
                presenter.Restore();
            }
            else
            {
                presenter.Maximize();
            }
        }
    }

    private void TabViewItemsSourceSample_AddTabButtonClick(TabView sender, object args)
    {
        NavigateToTool("Home");
    }

    private void TabViewItemsSourceSample_TabCloseRequested(
        TabView sender,
        TabViewTabCloseRequestedEventArgs args)
    {
        if (args.Item is TabInfo tabInfo)
        {
            TabManager.CloseTab(tabInfo);
        }
    }

    private void AppTabView_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (AppTabView.SelectedItem is TabInfo tabInfo)
        {
            TabManager.SetActiveTab(tabInfo);
        }
    }

    private void AppTabView_TabDragStarting(TabView sender, TabViewTabDragStartingEventArgs args)
    {
        if (args.Item is TabInfo tabInfo)
        {
            if (!ReferenceEquals(TabManager.SelectedTab, tabInfo))
            {
                TabManager.SetActiveTab(tabInfo);
            }

            args.Data.Properties.Add("TabInfo", tabInfo);
        }
    }

    private void AppTabView_TabDroppedOutside(TabView sender, TabViewTabDroppedOutsideEventArgs args)
    {
        if (args.Item is TabInfo tabInfo && tabInfo.PageType != typeof(HomePage))
        {
            DetachTabToSeparateWindow(tabInfo);
        }
    }

    private void DetachTabToSeparateWindow(TabInfo tabInfo)
    {
        if (!tabInfo.IsClosable)
        {
            return;
        }

        tabInfo.PageInstance ??= TabManager.GetOrCreatePage(tabInfo.PageType);

        if (ReferenceEquals(ContentFrame.Content, tabInfo.PageInstance))
        {
            ContentFrame.Content = null;
        }

        TabManager.CloseTab(tabInfo);
        ToolWindow toolWindow = new(tabInfo);
        toolWindow.Activate();
    }

    private void MenuFlyoutItem_Close_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement item && item.DataContext is TabInfo tabInfo)
        {
            TabManager.CloseTab(tabInfo);
        }
    }

    private void MenuFlyoutItem_Separate_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement item && item.DataContext is TabInfo tabInfo)
        {
            DetachTabToSeparateWindow(tabInfo);
        }
    }
}
