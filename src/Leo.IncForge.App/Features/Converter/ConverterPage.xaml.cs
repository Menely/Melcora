using System.Linq;

using Microsoft.Extensions.DependencyInjection;

using Leo.IncForge.App.Services;

namespace Leo.IncForge.App.Features.Converter;

/// <summary>
/// Страница инструмента «Конвертер».
/// Перепаковка контейнеров медиафайлов (MKV, MP4, WebM, AVI).
/// </summary>
public sealed partial class ConverterPage : Page
{
    /// <summary>
    /// ViewModel текущего инструмента.
    /// </summary>
    public ConverterViewModel ViewModel { get; }

    /// <summary>
    /// Максимальное число абзацев в журнале на экране.
    /// </summary>
    private const int MaxLogParagraphs = 1000;

    /// <summary>
    /// Обработчик прокрутки журнала. Хранится в поле, чтобы отписка
    /// выполнялась для того же экземпляра делегата.
    /// </summary>
    private readonly Microsoft.UI.Xaml.Input.PointerEventHandler _logWheelHandler;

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

    /// <summary>
    /// Инициализирует экземпляр <see cref="ConverterPage"/>.
    /// </summary>
    public ConverterPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<ConverterViewModel>();
        DataContext = ViewModel;
        InitializeComponent();

        UpdateLogDimBrush();
        ActualThemeChanged += OnActualThemeChanged;

        // Подписываемся на событие изменения аудиоформата
        AudioSettingsPanel.AudioFormatChanged += AudioSettingsPanel_AudioFormatChanged;
        ViewModel.PropertyChanged += ViewModel_PropertyChanged;
        ViewModel.Logs.CollectionChanged += Logs_CollectionChanged;

        _logWheelHandler = LogsScrollViewer_PointerWheelChanged;

        LogsScrollViewer.AddHandler(
            Microsoft.UI.Xaml.UIElement.PointerWheelChangedEvent,
            _logWheelHandler,
            handledEventsToo: true);

        // Страница может быть создана повторно при открытии инструмента
        // в отдельном окне. Без отписки предыдущий экземпляр удерживался
        // в памяти вместе со всем деревом элементов интерфейса.
        Unloaded += OnPageUnloaded;
    }

    private void OnPageUnloaded(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        AudioSettingsPanel.AudioFormatChanged -= AudioSettingsPanel_AudioFormatChanged;
        ViewModel.PropertyChanged -= ViewModel_PropertyChanged;
        ViewModel.Logs.CollectionChanged -= Logs_CollectionChanged;

        LogsScrollViewer.RemoveHandler(
            Microsoft.UI.Xaml.UIElement.PointerWheelChangedEvent,
            _logWheelHandler);

        Unloaded -= OnPageUnloaded;
    }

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

                var paragraph = new Microsoft.UI.Xaml.Documents.Paragraph();
                var fontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Consolas");

                // Служебные надписи приглушены общей кистью, основной текст
                // наследует цвет журнала, заданный в разметке через {ThemeResource}.
                var timeRun = new Microsoft.UI.Xaml.Documents.Run
                {
                    Text = $"[{item.FormattedTimestamp}] ",
                    Foreground = _logDimBrush,
                    FontFamily = fontFamily,
                    FontSize = 12
                };
                var bracket1Run = new Microsoft.UI.Xaml.Documents.Run { Text = "[", Foreground = _logDimBrush, FontFamily = fontFamily, FontSize = 12 };
                var levelRun = new Microsoft.UI.Xaml.Documents.Run { Text = item.Level, Foreground = _logDimBrush, FontFamily = fontFamily, FontSize = 12 };
                var bracket2Run = new Microsoft.UI.Xaml.Documents.Run { Text = "] ", Foreground = _logDimBrush, FontFamily = fontFamily, FontSize = 12 };
                var msgRun = new Microsoft.UI.Xaml.Documents.Run { Text = item.Message, FontFamily = fontFamily, FontSize = 12 };

                paragraph.Inlines.Add(timeRun);
                paragraph.Inlines.Add(bracket1Run);
                paragraph.Inlines.Add(levelRun);
                paragraph.Inlines.Add(bracket2Run);
                paragraph.Inlines.Add(msgRun);

                LogsRichText.Blocks.Add(paragraph);
            }

            // Старые записи удаляются: иначе журнал на экране рос
            // неограниченно и потреблял память вместе с деревом абзацев.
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

    /// <summary>
    /// Обрабатывает событие изменения выбранной категории в элементе Segmented.
    /// Переключает видимость панелей настроек (Видео, Аудио, Документы) в зависимости от выбранного индекса.
    /// </summary>
    /// <param name="sender">Источник события (Segmented).</param>
    /// <param name="e">Аргументы события выбора.</param>
    private void CategorySegmented_SelectionChanged(object sender, Microsoft.UI.Xaml.Controls.SelectionChangedEventArgs e)
    {
        // Предотвращение ошибок на этапе инициализации компонентов
        if (CategorySegmented == null || VideoSettingsPanel == null || AudioSettingsPanel == null || PhotoSettingsPanel == null || DocumentSettingsPanel == null)
        {
            return;
        }

        // Индекс 0 = Видео, 1 = Аудио, 2 = Документы, 3 = Фото
        VideoSettingsPanel.Visibility = CategorySegmented.SelectedIndex == 0 
            ? Microsoft.UI.Xaml.Visibility.Visible 
            : Microsoft.UI.Xaml.Visibility.Collapsed;
            
        AudioSettingsPanel.Visibility = CategorySegmented.SelectedIndex == 1 
            ? Microsoft.UI.Xaml.Visibility.Visible 
            : Microsoft.UI.Xaml.Visibility.Collapsed;
            
        DocumentSettingsPanel.Visibility = CategorySegmented.SelectedIndex == 2 
            ? Microsoft.UI.Xaml.Visibility.Visible 
            : Microsoft.UI.Xaml.Visibility.Collapsed;

        PhotoSettingsPanel.Visibility = CategorySegmented.SelectedIndex == 3 
            ? Microsoft.UI.Xaml.Visibility.Visible 
            : Microsoft.UI.Xaml.Visibility.Collapsed;

        // Обновляем видимость опции контейнера m4a при смене вкладки
        UpdateM4aToggleVisibility(AudioSettingsPanel.SelectedFormat);
    }

    /// <summary>
    /// Обрабатывает событие изменения формата в панели настроек аудио.
    /// </summary>
    private void AudioSettingsPanel_AudioFormatChanged(object? sender, string format)
    {
        UpdateM4aToggleVisibility(format);
    }

    /// <summary>
    /// Обновляет видимость опции "Упаковать в контейнер m4a" в зависимости от выбранной категории и формата.
    /// </summary>
    private void UpdateM4aToggleVisibility(string format)
    {
        if (M4aContainerPanel == null || CategorySegmented == null)
        {
            return;
        }

        // Показываем опцию только если мы во вкладке Аудио и выбран формат QAAC или ALAC
        bool shouldShow = CategorySegmented.SelectedIndex == 1 
            && (format == "QAAC" || format == "ALAC");

        M4aContainerPanel.Visibility = shouldShow 
            ? Microsoft.UI.Xaml.Visibility.Visible 
            : Microsoft.UI.Xaml.Visibility.Collapsed;
    }

    private void DropZone_DragEnter(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        DropZoneControl.SetHoverState(true);
    }

    private void DropZone_DragLeave(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        DropZoneControl.SetHoverState(false);
    }

    /// <summary>
    /// Обрабатывает перетаскивание элементов над зоной (разрешает копирование).
    /// </summary>
    private void DropZone_DragOver(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        e.AcceptedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.Copy;
        e.DragUIOverride.Caption = "Добавить файлы/папки";
    }

    private void UpdateLeftPaneVisibility()
    {
        if (LeftPaneSegmented == null || FilesListView == null || DropZoneControl == null || LogsScrollViewer == null)
        {
            return;
        }

        if (LeftPaneSegmented.SelectedIndex == 1)
        {
            FilesListView.Visibility = Microsoft.UI.Xaml.Visibility.Collapsed;
            DropZoneControl.Visibility = Microsoft.UI.Xaml.Visibility.Collapsed;
            LogsScrollViewer.Visibility = Microsoft.UI.Xaml.Visibility.Visible;
        }
        else
        {
            LogsScrollViewer.Visibility = Microsoft.UI.Xaml.Visibility.Collapsed;
            FilesListView.Visibility = ViewModel.HasFiles 
                ? Microsoft.UI.Xaml.Visibility.Visible 
                : Microsoft.UI.Xaml.Visibility.Collapsed;
            
            DropZoneControl.Visibility = ViewModel.HasFiles 
                ? Microsoft.UI.Xaml.Visibility.Collapsed 
                : Microsoft.UI.Xaml.Visibility.Visible;
        }
    }

    /// <summary>
    /// Обрабатывает событие добавления файлов через Drag and Drop.
    /// Передает список путей во ViewModel для добавления в очередь.
    /// Поддерживает рекурсивный поиск файлов в папках.
    /// </summary>
    private async void DropZone_Drop(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        DropZoneControl.SetHoverState(false);

        try
        {
            if (!e.DataView.Contains(Windows.ApplicationModel.DataTransfer.StandardDataFormats.StorageItems))
            {
                return;
            }

            var items = await e.DataView.GetStorageItemsAsync();

            var validExtensions = new System.Collections.Generic.HashSet<string>(StringComparer.OrdinalIgnoreCase)
            {
                ".mp4", ".mkv", ".avi", ".mov", ".webm", ".flv",
                ".jpg", ".jpeg", ".png", ".webp", ".avif", ".bmp", ".heic", ".gif", ".tiff",
                ".pdf", ".docx", ".doc", ".txt", ".rtf",
                ".mp3", ".wav", ".flac", ".m4a", ".aac", ".ogg", ".wma", ".alac", ".ape"
            };

            var filePaths = new System.Collections.Generic.List<string>();

            foreach (var item in items)
            {
                if (System.IO.Directory.Exists(item.Path))
                {
                    try
                    {
                        var dirFiles = System.IO.Directory
                            .GetFiles(item.Path, "*.*", System.IO.SearchOption.AllDirectories)
                            .Where(f => validExtensions.Contains(System.IO.Path.GetExtension(f)));

                        filePaths.AddRange(dirFiles);
                    }
                    catch (Exception ex)
                    {
                        // Каталог может быть недоступен для чтения или содержать
                        // циклические ссылки. Остальные каталоги обрабатываются.
                        ViewModel.AddLogLine(
                            "WRN",
                            $"Каталог {item.Path} пропущен: {ex.Message}");
                    }
                }
                else if (System.IO.File.Exists(item.Path)
                         && validExtensions.Contains(System.IO.Path.GetExtension(item.Path)))
                {
                    filePaths.Add(item.Path);
                }
            }

            if (filePaths.Count > 0)
            {
                ViewModel.AddFiles(filePaths);
                UpdateLeftPaneVisibility();
            }
        }
        catch (Exception ex)
        {
            // Обработчик события выполняется как async void: исключение здесь
            // привело бы к аварийному завершению приложения.
            ViewModel.AddLogLine("ERR", $"Не удалось получить перетащенные файлы: {ex.Message}");
        }
    }

    /// <summary>
    /// Обрабатывает клик по пункту "Конвертировать" для одного файла.
    /// </summary>
    private async void ConvertSingleFile_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem
            && menuItem.DataContext is ConversionFileItem fileItem)
        {
            try
            {
                await ViewModel.StartSingleFileConversionAsync(fileItem);
            }
            catch (Exception ex)
            {
                ViewModel.AddLogLine("ERR", $"Конвертация не выполнена: {ex.Message}");
            }
        }
    }

    /// <summary>
    /// Обрабатывает клик по пункту "Открыть" в контекстном меню.
    /// </summary>
    private void OpenFileLocation_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem &&
            menuItem.DataContext is ConversionFileItem fileItem)
        {
            FileLauncher.OpenFileLocation(fileItem.FilePath);
        }
    }

    /// <summary>
    /// Обрабатывает клик по пункту "🔍 Анализ MediaInfo" и открывает окно параметров.
    /// </summary>
    private async void OpenMediaInfo_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem
            && menuItem.DataContext is ConversionFileItem fileItem)
        {
            var window = new MediaInfoWindow();
            window.Activate();

            try
            {
                await window.AnalyzeFileAsync(fileItem.FilePath);
            }
            catch (Exception ex)
            {
                ViewModel.AddLogLine("ERR", $"Анализ MediaInfo не выполнен: {ex.Message}");
            }
        }
    }

    /// <summary>
    /// Обрабатывает клик по пункту "Удалить файл" в контекстном меню списка.
    /// </summary>
    private void RemoveFileItem_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem &&
            menuItem.DataContext is ConversionFileItem fileItem)
        {
            ViewModel.RemoveFileCommand.Execute(fileItem);
        }
    }

    /// <summary>
    /// Динамически изменяет текст пункта меню в зависимости от того, выделен ли файл.
    /// </summary>
    private void FileItemMenuFlyout_Opening(object sender, object e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyout menuFlyout &&
            menuFlyout.Target is Microsoft.UI.Xaml.FrameworkElement targetElement &&
            targetElement.DataContext is ConversionFileItem fileItem)
        {
            if (menuFlyout.Items.Count > 3 && menuFlyout.Items[3] is Microsoft.UI.Xaml.Controls.MenuFlyoutItem toggleItem)
            {
                bool isSelected = FilesListView.SelectedItems.Contains(fileItem);
                toggleItem.Text = isSelected ? "Снять выделение" : "Выделить";
            }
        }
    }

    /// <summary>
    /// Обрабатывает клик по пункту "Выделить" / "Снять выделение" в контекстном меню списка.
    /// </summary>
    private void ToggleSelectionFileItem_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        if (sender is Microsoft.UI.Xaml.Controls.MenuFlyoutItem menuItem &&
            menuItem.DataContext is ConversionFileItem fileItem)
        {
            if (FilesListView.SelectedItems.Contains(fileItem))
            {
                FilesListView.SelectedItems.Remove(fileItem);
            }
            else
            {
                FilesListView.SelectedItems.Add(fileItem);
            }
        }
    }

    /// <summary>
    /// Обрабатывает клик по пункту "Удалить выбранные" в контекстном меню списка.
    /// </summary>
    private void RemoveSelected_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        var selectedItems = FilesListView.SelectedItems.Cast<ConversionFileItem>().ToList();
        foreach (var item in selectedItems)
        {
            ViewModel.RemoveFileCommand.Execute(item);
        }
    }

    /// <summary>
    /// Обрабатывает изменение выделения файлов в списке.
    /// Передает выбранные элементы во ViewModel для обновления статистики.
    /// </summary>
    private void FilesListView_SelectionChanged(object sender, Microsoft.UI.Xaml.Controls.SelectionChangedEventArgs e)
    {
        var selectedItems = FilesListView.SelectedItems.Cast<ConversionFileItem>().ToList();
        ViewModel.UpdateSelectionStatistics(selectedItems);

        if (RemoveSelectedMenuItem != null)
        {
            RemoveSelectedMenuItem.Visibility = selectedItems.Count > 0 
                ? Microsoft.UI.Xaml.Visibility.Visible 
                : Microsoft.UI.Xaml.Visibility.Collapsed;
        }
    }

    private void SelectAll_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        SelectAll();
    }

    private void ClearSelection_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        ClearSelection();
    }

    public void SelectAll()
    {
        if (FilesListView != null)
            FilesListView.SelectAll();
    }

    public bool ClearSelection()
    {
        if (FilesListView != null && FilesListView.SelectedItems.Count > 0)
        {
            FilesListView.SelectedItems.Clear();
            return true;
        }
        return false;
    }

    /// <summary>
    /// Обрабатывает прокрутку колесика мыши над логами.
    /// Если зажат Shift, транслирует прокрутку в горизонтальную плоскость.
    /// </summary>
    private void LogsScrollViewer_PointerWheelChanged(object sender, Microsoft.UI.Xaml.Input.PointerRoutedEventArgs e)
    {
        var properties = e.GetCurrentPoint(LogsScrollViewer).Properties;
        if (properties.IsHorizontalMouseWheel)
        {
            return;
        }

        var modifiers = e.KeyModifiers;
        if (modifiers.HasFlag(Windows.System.VirtualKeyModifiers.Shift))
        {
            int delta = properties.MouseWheelDelta;
            LogsScrollViewer.ChangeView(LogsScrollViewer.HorizontalOffset - delta, null, null);
            e.Handled = true;
        }
    }

    /// <summary>
    /// Открывает системный диалог выбора папки назначения для сохранения результатов.
    /// </summary>
    private async void BrowseButton_Click(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        await BrowseFilesAsync();
    }

    /// <summary>
    /// Открывает системный диалог выбора папки назначения для сохранения результатов конвертации.
    /// Возвращает управление только после закрытия диалога пользователем.
    /// </summary>
    public async Task BrowseFilesAsync()
    {
        try
        {
            var picker = new Windows.Storage.Pickers.FolderPicker();

            // Диалог привязывается к окну, в котором размещена страница:
            // при открытии инструмента в отдельном окне диалог
            // появлялся поверх главного окна.
            var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(
                Microsoft.UI.Xaml.Window.Current ?? App.Current.MainWindow);

            WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);

            picker.SuggestedStartLocation = Windows.Storage.Pickers.PickerLocationId.Desktop;
            picker.FileTypeFilter.Add("*");

            Windows.Storage.StorageFolder? folder = await picker.PickSingleFolderAsync();

            if (folder is not null)
            {
                ViewModel.TargetDirectory = folder.Path;
            }
        }
        catch (Exception ex)
        {
            // Обработчик диалога выполняется в контексте события:
            // необработанное исключение завершало бы приложение.
            ViewModel.AddLogLine("ERR", $"Не удалось выбрать папку: {ex.Message}");
        }
    }
}
