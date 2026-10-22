using System;
using System.Collections.Generic;
using System.Threading.Tasks;
using Microsoft.Extensions.Logging;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;
using Windows.UI.Core;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// Обработчик глобального клавиатурного и мышиного ввода для главной страницы навигации.
/// Управляет горячими клавишами (Ctrl+A, Ctrl+O, Ctrl+V, Escape) и вставкой из буфера обмена.
/// </summary>
public sealed class MainPageInputHandler
{
    private readonly TabManager _tabManager;
    private readonly Action _navigateToHome;
    private readonly ILogger? _logger;

    public MainPageInputHandler(
        TabManager tabManager,
        Action navigateToHome,
        ILogger? logger = null)
    {
        _tabManager = tabManager;
        _navigateToHome = navigateToHome;
        _logger = logger;
    }

    /// <summary>
    /// Обрабатывает нажатия дополнительных кнопок мыши (например, боковая кнопка назад XButton1).
    /// </summary>
    public void HandlePointerPressed(UIElement sender, PointerRoutedEventArgs e)
    {
        var properties = e.GetCurrentPoint(sender).Properties;
        if (properties.PointerUpdateKind != PointerUpdateKind.XButton1Pressed)
        {
            return;
        }

        if (_tabManager.SelectedTab?.PageInstance is not Page page)
        {
            return;
        }

        bool selectionCleared = TryClearSelection(page);
        if (!selectionCleared && _tabManager.SelectedTab is { IsClosable: true } tab)
        {
            _tabManager.CloseTab(tab);
            _navigateToHome();
        }

        e.Handled = true;
    }

    /// <summary>
    /// Обрабатывает сочетания клавиш окна.
    /// </summary>
    public async Task HandleKeyDownAsync(XamlRoot? xamlRoot, KeyRoutedEventArgs e)
    {
        try
        {
            var ctrlState = InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control);
            bool isCtrl = (ctrlState & CoreVirtualKeyStates.Down) != 0;

            if (FocusManager.GetFocusedElement(xamlRoot) is TextBox)
            {
                return;
            }

            if (_tabManager.SelectedTab?.PageInstance is not Page page)
            {
                return;
            }

            bool handled = false;

            if (isCtrl && e.Key == VirtualKey.A)
            {
                handled = TrySelectAll(page);
            }
            else if (e.Key == VirtualKey.Escape)
            {
                bool selectionCleared = TryClearSelection(page);
                if (!selectionCleared && _tabManager.SelectedTab is { IsClosable: true } tab)
                {
                    _tabManager.CloseTab(tab);
                    _navigateToHome();
                }
                handled = true;
            }
            else if (isCtrl && e.Key == VirtualKey.O)
            {
                handled = await TryBrowseFilesAsync(page);
            }
            else if (isCtrl && e.Key == VirtualKey.V)
            {
                handled = await PasteFromClipboardAsync(page);
            }

            if (handled)
            {
                e.Handled = true;
            }
        }
        catch (Exception ex)
        {
            _logger?.LogError(ex, "Ошибка обработки сочетания клавиш в главном окне.");
        }
    }

    private static bool TrySelectAll(Page page)
    {
        if (page is ConverterPage cp) { cp.SelectAll(); return true; }
        if (page is ExtractorPage ep) { ep.SelectAll(); return true; }
        return false;
    }

    private static bool TryClearSelection(Page page)
    {
        if (page is ConverterPage cp) return cp.ClearSelection();
        if (page is ExtractorPage ep) return ep.ClearSelection();
        return false;
    }

    private static async Task<bool> TryBrowseFilesAsync(Page page)
    {
        if (page is ConverterPage cp) { await cp.BrowseFilesAsync(); return true; }
        if (page is ExtractorPage ep) { await ep.BrowseFilesAsync(); return true; }
        return false;
    }

    private static async Task<bool> PasteFromClipboardAsync(Page page)
    {
        DataPackageView view = Clipboard.GetContent();

        if (view.Contains(StandardDataFormats.StorageItems))
        {
            var items = await view.GetStorageItemsAsync();
            List<string> filePaths = [];
            foreach (var item in items)
            {
                filePaths.Add(item.Path);
            }

            if (page.DataContext is ConverterViewModel cvm)
            {
                cvm.AddFiles(filePaths);
                return true;
            }

            if (page.DataContext is ExtractorViewModel evm)
            {
                evm.AddFiles(filePaths);
                return true;
            }
        }

        if (view.Contains(StandardDataFormats.Text))
        {
            string text = await view.GetTextAsync();
            if (page.DataContext is DownloaderViewModel dvm && !string.IsNullOrWhiteSpace(text))
            {
                dvm.Url = text.Trim();
                return true;
            }
        }

        return false;
    }
}
