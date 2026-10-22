using System;
using System.Linq;

using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Microsoft.UI.Xaml.Controls;

using Leo.IncForge.App.Services;
using Leo.IncForge.App.Features.Extractor;

namespace Leo.IncForge.App.Features.Extractor;

/// <summary>
/// Страница инструмента «Экстрактор».
/// Извлечение аудио-, видео- и субтитровых потоков.
/// </summary>
public sealed partial class ExtractorPage : Page
{
    private readonly ILogger<ExtractorPage>? _logger;

    public ExtractorViewModel ViewModel { get; }

    /// <summary>
    /// Максимальное число абзацев в журнале на экране.
    /// </summary>
    private const int MaxLogParagraphs = 1000;

    /// <summary>
    /// Приглушённая кисть служебных надписей журнала (время, уровень, скобки).
    /// </summary>
    /// <remarks>
    /// Экземпляр общий для всех строк журнала, поэтому при смене темы окна
    /// достаточно обновить его цвет: уже выведенные строки перекрасятся
    /// автоматически. Оттенок получается уменьшением прозрачности основного
    /// цвета журнала, который задан в разметке через {ThemeResource}.
    /// </remarks>
    private readonly Microsoft.UI.Xaml.Media.SolidColorBrush _logDimBrush = new();

    public ExtractorPage()
    {
        _logger = App.Current.Services.GetService<ILogger<ExtractorPage>>();
        InitializeComponent();
        ViewModel = App.Current.Services.GetRequiredService<ExtractorViewModel>();

        UpdateLogDimBrush();
        ActualThemeChanged += OnActualThemeChanged;

        // Подписка на изменения коллекции логов для автопрокрутки
        ViewModel.Logs.CollectionChanged += Logs_CollectionChanged;
        ViewModel.PropertyChanged += ViewModel_PropertyChanged;

        // Инструмент можно открыть в нескольких вкладках и отдельных окнах.
        // Без отписки предыдущие экземпляры страницы удерживались в памяти.
        Unloaded += OnPageUnloaded;
    }

    private void OnPageUnloaded(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        ViewModel.Logs.CollectionChanged -= Logs_CollectionChanged;
        ViewModel.PropertyChanged -= ViewModel_PropertyChanged;

        Unloaded -= OnPageUnloaded;
    }

    public Microsoft.UI.Xaml.Visibility BoolToVis(bool value) => value ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;
    public Microsoft.UI.Xaml.Visibility CountToVis(int count) => count > 0 ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Пересчитывает цвет приглушённой кисти журнала под текущую тему окна.
    /// </summary>
    private void UpdateLogDimBrush()
    {
        if (LogsRichText.Foreground is Microsoft.UI.Xaml.Media.SolidColorBrush primary)
        {
            Windows.UI.Color color = primary.Color;
            Windows.UI.Color dimmed = Windows.UI.Color.FromArgb(
                (byte)(color.A * 0.65),
                color.R,
                color.G,
                color.B);

            // Цвет меняется только при реальном отличии: иначе каждая новая
            // строка журнала вызывала бы перерисовку всех абзацев.
            if (_logDimBrush.Color != dimmed)
            {
                _logDimBrush.Color = dimmed;
            }
        }
    }

    /// <summary>
    /// Обработчик смены темы окна: обновляет приглушённую кисть журнала.
    /// </summary>
    private void OnActualThemeChanged(FrameworkElement sender, object args)
    {
        UpdateLogDimBrush();
    }

    private void Logs_CollectionChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
    {
        if (e.Action == System.Collections.Specialized.NotifyCollectionChangedAction.Add && e.NewItems != null)
        {
            foreach (LogMessageItem item in e.NewItems)
            {
                // Цвет служебных надписей уточняется перед добавлением строки:
                // это страховка на случай, если событие смены темы не сработало.
                UpdateLogDimBrush();

                Microsoft.UI.Xaml.Documents.Paragraph paragraph = new();
                Microsoft.UI.Xaml.Media.FontFamily fontFamily = new("Consolas");

                // Служебные надписи приглушены общей кистью, основной текст
                // наследует цвет журнала, заданный в разметке через {ThemeResource}.
                Microsoft.UI.Xaml.Documents.Run timeRun = new()
                {
                    Text = $"[{item.FormattedTimestamp}] ",
                    Foreground = _logDimBrush,
                    FontFamily = fontFamily,
                    FontSize = 12
                };
                Microsoft.UI.Xaml.Documents.Run bracket1Run = new() { Text = "[", Foreground = _logDimBrush, FontFamily = fontFamily, FontSize = 12 };
                Microsoft.UI.Xaml.Documents.Run levelRun = new() { Text = item.Level, Foreground = _logDimBrush, FontFamily = fontFamily, FontSize = 12 };
                Microsoft.UI.Xaml.Documents.Run bracket2Run = new() { Text = "] ", Foreground = _logDimBrush, FontFamily = fontFamily, FontSize = 12 };
                Microsoft.UI.Xaml.Documents.Run msgRun = new() { Text = item.Message, FontFamily = fontFamily, FontSize = 12 };

                paragraph.Inlines.Add(timeRun);
                paragraph.Inlines.Add(bracket1Run);
                paragraph.Inlines.Add(levelRun);
                paragraph.Inlines.Add(bracket2Run);
                paragraph.Inlines.Add(msgRun);

                LogsRichText.Blocks.Add(paragraph);
            }

            // Старые записи удаляются: журнал на экране иначе рос
            // неограниченно вместе с деревом абзацев.
            while (LogsRichText.Blocks.Count > MaxLogParagraphs)
            {
                LogsRichText.Blocks.RemoveAt(0);
            }

            bool isNearBottom = LogsScrollViewer.VerticalOffset >= LogsScrollViewer.ScrollableHeight - 20;

            if (isNearBottom || LogsScrollViewer.ScrollableHeight == 0)
            {
                LogsRichText.UpdateLayout();
                LogsScrollViewer.ChangeView(null, LogsScrollViewer.ScrollableHeight, null);
            }
        }
        else if (e.Action == System.Collections.Specialized.NotifyCollectionChangedAction.Reset)
        {
            LogsRichText.Blocks.Clear();
        }
    }

    private void ViewModel_PropertyChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(ViewModel.HasFiles))
        {
            UpdateLeftPaneVisibility();
        }
    }

    private void LeftPaneSegmented_SelectionChanged(object sender, Microsoft.UI.Xaml.Controls.SelectionChangedEventArgs e)
    {
        UpdateLeftPaneVisibility();
    }

    private void UpdateLeftPaneVisibility()
    {
        if (LeftPaneSegmented == null
            || FilesTreeView == null
            || FilesSimpleListView == null
            || FilesTreeViewContainer == null
            || DropZoneControl == null
            || LogsScrollViewer == null)
        {
            return;
        }

        FilesSimpleListView.Visibility = Microsoft.UI.Xaml.Visibility.Collapsed;
        FilesTreeViewContainer.Visibility = Microsoft.UI.Xaml.Visibility.Collapsed;
        LogsScrollViewer.Visibility = Microsoft.UI.Xaml.Visibility.Collapsed;

        if (LeftPaneSegmented.SelectedIndex == 2)
        {
            LogsScrollViewer.Visibility = Microsoft.UI.Xaml.Visibility.Visible;
            DropZoneControl.Visibility = Microsoft.UI.Xaml.Visibility.Collapsed;
        }
        else if (LeftPaneSegmented.SelectedIndex == 1)
        {
            FilesTreeViewContainer.Visibility = ViewModel.HasFiles
                ? Microsoft.UI.Xaml.Visibility.Visible
                : Microsoft.UI.Xaml.Visibility.Collapsed;

            DropZoneControl.Visibility = ViewModel.HasFiles
                ? Microsoft.UI.Xaml.Visibility.Collapsed
                : Microsoft.UI.Xaml.Visibility.Visible;
        }
        else // 0
        {
            FilesSimpleListView.Visibility = ViewModel.HasFiles
                ? Microsoft.UI.Xaml.Visibility.Visible
                : Microsoft.UI.Xaml.Visibility.Collapsed;

            DropZoneControl.Visibility = ViewModel.HasFiles
                ? Microsoft.UI.Xaml.Visibility.Collapsed
                : Microsoft.UI.Xaml.Visibility.Visible;
        }
    }

    private void DropZone_DragEnter(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        DropZoneControl.SetHoverState(true);
    }

    private void DropZone_DragLeave(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        DropZoneControl.SetHoverState(false);
    }

    private void DropZone_DragOver(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        e.AcceptedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.Copy;
        e.DragUIOverride.Caption = "Добавить медиафайлы";
    }

    private async void DropZone_Drop(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        DropZoneControl.SetHoverState(false);

        if (e.DataView.Contains(Windows.ApplicationModel.DataTransfer.StandardDataFormats.StorageItems))
        {
            var items = await e.DataView.GetStorageItemsAsync();
            
            var validExtensions = new System.Collections.Generic.HashSet<string>(StringComparer.OrdinalIgnoreCase)
            {
                ".mp4", ".mkv", ".avi", ".mov", ".webm", ".flv", ".ts", ".m2ts"
            };

            var filePaths = new System.Collections.Generic.List<string>();

            foreach (var item in items)
            {
                if (System.IO.Directory.Exists(item.Path))
                {
                    try
                    {
                        string[] dirFiles = System.IO.Directory.GetFiles(item.Path, "*.*", System.IO.SearchOption.AllDirectories);
                        filePaths.AddRange(dirFiles.Where(f => validExtensions.Contains(System.IO.Path.GetExtension(f))));
                    }
                    catch (Exception ex)
                    {
                        _logger?.LogWarning(ex, "Ошибка при сканировании каталога {Path}", item.Path);
                    }
                }
                else if (System.IO.File.Exists(item.Path) && validExtensions.Contains(System.IO.Path.GetExtension(item.Path)))
                {
                    filePaths.Add(item.Path);
                }
            }

            if (filePaths.Count > 0)
            {
                ViewModel.AddFiles(filePaths);
                LeftPaneSegmented.SelectedIndex = 1;
                UpdateLeftPaneVisibility();
            }
        }
    }

    private void FilesTreeView_ItemInvoked(Microsoft.UI.Xaml.Controls.TreeView sender, Microsoft.UI.Xaml.Controls.TreeViewItemInvokedEventArgs args)
    {
        if (args.InvokedItem is ExtractorTreeNode node)
        {
            if (node.IsChecked == true)
            {
                node.IsChecked = false;
            }
            else
            {
                node.IsChecked = true;
            }
        }
    }

    private void FilesSimpleListView_SelectionChanged(object sender, Microsoft.UI.Xaml.Controls.SelectionChangedEventArgs e)
    {
        if (RemoveSelectedSimpleMenuItem != null)
        {
            RemoveSelectedSimpleMenuItem.Visibility = FilesSimpleListView.SelectedItems.Count > 0 
                ? Microsoft.UI.Xaml.Visibility.Visible 
                : Microsoft.UI.Xaml.Visibility.Collapsed;
        }
    }

    private void SelectAllSimple_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        SelectAll();
    }

    private void ClearSelectionSimple_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        ClearSelection();
    }

    public void SelectAll()
    {
        if (FilesSimpleListView != null)
            FilesSimpleListView.SelectAll();
    }

    public bool ClearSelection()
    {
        if (FilesSimpleListView != null && FilesSimpleListView.SelectedItems.Count > 0)
        {
            FilesSimpleListView.SelectedItems.Clear();
            return true;
        }
        return false;
    }

    private void RemoveSelectedSimple_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        var selectedItems = FilesSimpleListView.SelectedItems.Cast<ExtractorTreeNode>().ToList();
        foreach (var item in selectedItems)
        {
            ViewModel.RemoveTreeNodeCommand.Execute(item);
        }
    }

    private void SimpleFileItemMenuFlyout_Opening(object sender, object e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyout menuFlyout &&
            menuFlyout.Target is Microsoft.UI.Xaml.FrameworkElement targetElement &&
            targetElement.DataContext is ExtractorTreeNode fileItem)
        {
            if (menuFlyout.Items.Count > 2 && menuFlyout.Items[2] is Microsoft.UI.Xaml.Controls.MenuFlyoutItem toggleItem)
            {
                bool isSelected = FilesSimpleListView.SelectedItems.Contains(fileItem);
                toggleItem.Text = isSelected ? "Снять выделение" : "Выделить";
            }
        }
    }

    private void ToggleSelectionSimpleFileItem_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem &&
            menuItem.DataContext is ExtractorTreeNode fileItem)
        {
            if (FilesSimpleListView.SelectedItems.Contains(fileItem))
            {
                FilesSimpleListView.SelectedItems.Remove(fileItem);
            }
            else
            {
                FilesSimpleListView.SelectedItems.Add(fileItem);
            }
        }
    }

    private void RemoveSimpleFileItem_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        ExtractorTreeNode? target = null;
        if (sender is Microsoft.UI.Xaml.Controls.Button btn && btn.DataContext is ExtractorTreeNode nodeFromBtn)
        {
            target = nodeFromBtn;
        }
        else if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem && menuItem.DataContext is ExtractorTreeNode nodeFromMenu)
        {
            target = nodeFromMenu;
        }

        if (target != null)
        {
            ViewModel.RemoveTreeNodeCommand.Execute(target);
        }
    }

    private void OpenFileLocationSimple_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem &&
            menuItem.DataContext is ExtractorTreeNode fileItem)
        {
            FileLauncher.OpenFileLocation(fileItem.FilePath, _logger);
        }
    }

    private async void OpenMediaInfoSimple_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem
            && menuItem.DataContext is ExtractorTreeNode fileItem)
        {
            var window = new MediaInfoWindow();
            window.Activate();

            try
            {
                await window.AnalyzeFileAsync(fileItem.FilePath);
            }
            catch (Exception ex)
            {
                // Обработчик события выполняется как async void:
                // необработанное исключение завершало бы приложение.
                ViewModel.AddLogLine("ERR", $"Анализ MediaInfo не выполнен: {ex.Message}");
            }
        }
    }

    private async void BrowseButton_Click(
        object sender,
        Microsoft.UI.Xaml.RoutedEventArgs e
    )
    {
        await BrowseFilesAsync();
    }

    /// <summary>
    /// Открывает системный диалог выбора папки назначения для сохранения извлечённых потоков.
    /// Возвращает управление только после закрытия диалога пользователем.
    /// </summary>
    public async Task BrowseFilesAsync()
    {
        try
        {
            var picker = new Windows.Storage.Pickers.FolderPicker();

            // Диалог привязывается к окну страницы: при размещении инструмента
            // в отдельном окне он появлялся поверх главного.
            var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(
                Microsoft.UI.Xaml.Window.Current ?? App.Current.MainWindow);

            WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);

            picker.SuggestedStartLocation = Windows.Storage.Pickers.PickerLocationId.Desktop;
            picker.FileTypeFilter.Add("*");

            var folder = await picker.PickSingleFolderAsync();

            if (folder is not null)
            {
                ViewModel.TargetDirectory = folder.Path;
            }
        }
        catch (Exception ex)
        {
            ViewModel.AddLogLine("ERR", $"Не удалось выбрать папку: {ex.Message}");
        }
    }

    private void OpenTargetFolder_Click(
        object sender,
        Microsoft.UI.Xaml.RoutedEventArgs e
    )
    {
        if (!string.IsNullOrEmpty(ViewModel.TargetDirectory)
            && System.IO.Directory.Exists(ViewModel.TargetDirectory))
        {
            FileLauncher.OpenDirectory(ViewModel.TargetDirectory, _logger);
        }
    }
}
