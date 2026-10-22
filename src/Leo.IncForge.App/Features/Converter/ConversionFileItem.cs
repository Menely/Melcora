using System.Collections.Specialized;
using System.ComponentModel;

namespace Leo.IncForge.App.Features.Converter;

/// <summary>
/// Представляет файл в очереди на конвертацию.
/// </summary>
public partial class ConversionFileItem : ObservableObject
{
    /// <summary>
    /// Абсолютный путь к исходному файлу.
    /// </summary>
    public string FilePath { get; }

    /// <summary>
    /// Имя файла для отображения.
    /// </summary>
    public string FileName { get; }

    /// <summary>
    /// Размер файла в байтах.
    /// </summary>
    public long FileSize { get; }

    /// <summary>
    /// Порядковый номер файла в списке (1-based).
    /// </summary>
    [ObservableProperty]
    private int _index;

    /// <summary>
    /// Иконка для отображения в списке в зависимости от типа файла (Glyph).
    /// </summary>
    public string FileIconGlyph { get; }

    /// <summary>
    /// Статус обработки файла.
    /// </summary>
    [ObservableProperty]
    private string _status = "Ожидание";

    /// <summary>
    /// Флаг, указывающий на процесс загрузки информации о потоках.
    /// </summary>
    [ObservableProperty]
    private bool _isLoadingStreams;

    /// <summary>
    /// Флаг, указывающий, развернут ли список потоков.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ExpandedGlyph))]
    [NotifyPropertyChangedFor(nameof(StreamsVisibility))]
    private bool _isExpanded = true;

    /// <summary>
    /// Иконка для кнопки разворачивания.
    /// </summary>
    public string ExpandedGlyph => IsExpanded ? "\uE70D" : "\uE76C";

    public Microsoft.UI.Xaml.Visibility StreamsVisibility => IsExpanded
        ? Microsoft.UI.Xaml.Visibility.Visible
        : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Флаг, блокирующий рекурсивное обновление чекбоксов.
    /// </summary>
    private bool _isUpdatingSelection;

    /// <summary>
    /// Состояние чекбокса файла (true/false/null=частичное).
    /// </summary>
    [ObservableProperty]
    private bool? _areAllStreamsSelected = true;

    /// <summary>
    /// Коллекция медиапотоков внутри файла.
    /// </summary>
    public System.Collections.ObjectModel.ObservableCollection<MediaStreamItem> Streams { get; } = new();

    /// <summary>
    /// Обработчик изменения состояния главного чекбокса файла.
    /// При true — выбрать все потоки, при false — снять все.
    /// </summary>
    partial void OnAreAllStreamsSelectedChanged(bool? value)
    {
        if (_isUpdatingSelection || value is null)
            return;

        _isUpdatingSelection = true;
        bool select = value == true;
        foreach (MediaStreamItem stream in Streams)
        {
            stream.IsSelected = select;
        }
        _isUpdatingSelection = false;
    }

    /// <summary>
    /// Обновляет состояние главного чекбокса
    /// на основе состояния дочерних потоков.
    /// </summary>
    private void RefreshSelectionState()
    {
        if (_isUpdatingSelection || Streams.Count == 0)
            return;

        int selected = 0;
        foreach (MediaStreamItem stream in Streams)
        {
            if (stream.IsSelected) selected++;
        }

        _isUpdatingSelection = true;
        if (selected == 0)
            AreAllStreamsSelected = false;
        else if (selected == Streams.Count)
            AreAllStreamsSelected = true;
        else
            AreAllStreamsSelected = null;
        _isUpdatingSelection = false;
    }

    /// <summary>
    /// Подписывает поток на обновление общего состояния.
    /// </summary>
    public void SubscribeToStreamChanges()
    {
        foreach (MediaStreamItem stream in Streams)
        {
            stream.PropertyChanged += OnStreamPropertyChanged;
        }
    }

    private void OnStreamPropertyChanged(
        object? sender,
        PropertyChangedEventArgs e
    )
    {
        if (e.PropertyName == nameof(MediaStreamItem.IsSelected))
        {
            RefreshSelectionState();
        }
    }

    /// <summary>
    /// Создает новый экземпляр <see cref="ConversionFileItem"/>.
    /// </summary>
    public ConversionFileItem(string filePath)
    {
        FilePath = filePath;
        FileName = System.IO.Path.GetFileName(filePath);
        
        try
        {
            var info = new System.IO.FileInfo(filePath);
            FileSize = info.Length;
        }
        catch
        {
            FileSize = 0;
        }

        FileIconGlyph = DetermineIconGlyph(filePath);
    }

    /// <summary>
    /// Определяет иконку (Glyph) на основе расширения файла.
    /// </summary>
    private static string DetermineIconGlyph(string filePath)
    {
        string ext = System.IO.Path.GetExtension(filePath).ToLowerInvariant();
        return ext switch
        {
            ".mp3" or ".wav" or ".flac" or ".aac" or ".m4a" or ".ogg" or ".opus" or ".ac3" or ".eac3" => "\uE8D6", // Аудио
            ".mp4" or ".mkv" or ".avi" or ".mov" or ".webm" or ".wmv" => "\uE714", // Видео
            ".pdf" or ".docx" or ".txt" or ".rtf" => "\uE8A5", // Документ
            _ => "\uE8A5" // По умолчанию
        };
    }
}
