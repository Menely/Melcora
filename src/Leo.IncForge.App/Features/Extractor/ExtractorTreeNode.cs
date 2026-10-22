using System.Collections.ObjectModel;
using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;

namespace Leo.IncForge.App.Features.Extractor;

/// <summary>
/// Узел дерева экстрактора.
/// Представляет либо файл (корневой узел), либо поток
/// (дочерний узел). Аналог QTreeWidgetItem из
/// референсного проекта k-tools.
/// </summary>
public partial class ExtractorTreeNode : ObservableObject
{
    /// <summary>
    /// Текст для отображения в дереве.
    /// Для файлов: имя файла + размер.
    /// Для потоков: форматированная строка с кодеком,
    /// языком, разрешением и т.д.
    /// </summary>
    public string DisplayText { get; }

    /// <summary>
    /// Глиф иконки из Segoe Fluent Icons.
    /// </summary>
    public string IconGlyph { get; }

    /// <summary>
    /// Путь к исходному файлу (заполнен у всех узлов).
    /// </summary>
    public string FilePath { get; }

    /// <summary>
    /// Индекс потока в контейнере (-1 для файловых узлов).
    /// </summary>
    public int TrackIndex { get; init; } = -1;

    /// <summary>
    /// Тип потока: video/audio/subtitle/attachment.
    /// Пустая строка для файловых узлов.
    /// </summary>
    public string TrackType { get; init; } = string.Empty;

    /// <summary>
    /// Кодек потока (например, "h264", "aac", "subrip").
    /// </summary>
    public string Codec { get; init; } = string.Empty;

    /// <summary>
    /// Язык потока (например, "rus", "eng").
    /// </summary>
    public string Language { get; init; } = string.Empty;

    /// <summary>
    /// Заголовок/название потока (например, "Дубляж", "Full Subs").
    /// </summary>
    public string TrackTitle { get; init; } = string.Empty;

    /// <summary>
    /// Имя файла без пути.
    /// </summary>
    public string FileName => System.IO.Path.GetFileName(FilePath);

    /// <summary>
    /// Отформатированный размер файла (только для файлов).
    /// </summary>
    public string FileSizeStr { get; init; } = string.Empty;

    /// <summary>
    /// Начертание шрифта: полужирное для файла, обычное для дорожки (как в k-tools).
    /// </summary>
    public Windows.UI.Text.FontWeight FontWeight => IsFileNode 
        ? Microsoft.UI.Text.FontWeights.SemiBold 
        : Microsoft.UI.Text.FontWeights.Normal;

    /// <summary>
    /// Флаг видимости узла в TreeView на основе активных фильтров.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(Visibility))]
    private bool _isVisible = true;

    /// <summary>
    /// Состояние видимости для прямого связывания с UI.
    /// </summary>
    public Microsoft.UI.Xaml.Visibility Visibility => IsVisible ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;

    /// <summary>
    /// Является ли этот узел файловым (корневым).
    /// </summary>
    public bool IsFileNode { get; }

    /// <summary>
    /// Ссылка на родительский узел (null для корневых).
    /// </summary>
    public ExtractorTreeNode? Parent { get; set; }

    /// <summary>
    /// Дочерние узлы (потоки для файлового узла).
    /// </summary>
    public ObservableCollection<ExtractorTreeNode> Children
    { get; } = [];

    /// <summary>
    /// Блокировка рекурсивного обновления чекбоксов.
    /// </summary>
    private bool _isUpdating;

    /// <summary>
    /// Состояние чекбокса: true/false/null (tri-state).
    /// Tri-state используется только для файловых узлов
    /// (аналог Qt.ItemFlag.ItemIsAutoTristate).
    /// </summary>
    [ObservableProperty]
    private bool? _isChecked = false;

    /// <summary>
    /// Развернут ли узел (только для файловых).
    /// </summary>
    [ObservableProperty]
    private bool _isExpanded = true;

    /// <summary>
    /// Идёт ли загрузка информации о потоках.
    /// </summary>
    [ObservableProperty]
    private bool _isLoading;

    /// <summary>
    /// Конструктор файлового узла.
    /// </summary>
    public ExtractorTreeNode(
        string filePath,
        string displayText,
        string iconGlyph,
        string fileSizeStr = ""
    )
    {
        FilePath = filePath;
        DisplayText = displayText;
        IconGlyph = iconGlyph;
        FileSizeStr = fileSizeStr;
        IsFileNode = true;
    }

    /// <summary>
    /// Конструктор узла потока.
    /// </summary>
    public ExtractorTreeNode(
        string filePath,
        int trackIndex,
        string trackType,
        string displayText,
        string iconGlyph
    )
    {
        FilePath = filePath;
        TrackIndex = trackIndex;
        TrackType = trackType;
        DisplayText = displayText;
        IconGlyph = iconGlyph;
        IsFileNode = false;
    }

    /// <summary>
    /// Перегруженный конструктор узла потока с метаданными.
    /// </summary>
    public ExtractorTreeNode(
        string filePath,
        int trackIndex,
        string trackType,
        string displayText,
        string iconGlyph,
        string codec,
        string language,
        string trackTitle
    ) : this(filePath, trackIndex, trackType, displayText, iconGlyph)
    {
        Codec = codec;
        Language = language;
        TrackTitle = trackTitle;
    }

    /// <summary>
    /// Колбэк для уведомления об изменении состояния чекбокса.
    /// </summary>
    public Action<ExtractorTreeNode>? OnNodeCheckStateChanged { get; set; }

    /// <summary>
    /// Обработчик изменения состояния чекбокса.
    /// При изменении файлового узла — распространяет
    /// состояние на всех ВИДИМЫХ детей. При изменении потока —
    /// пересчитывает состояние родителя.
    /// </summary>
    partial void OnIsCheckedChanged(bool? value)
    {
        if (_isUpdating) return;

        if (IsFileNode && value.HasValue)
        {
            // Распространяем состояние только на видимых детей
            _isUpdating = true;
            bool select = value.Value;
            foreach (ExtractorTreeNode child in Children)
            {
                if (!child.IsVisible) continue;
                child._isUpdating = true;
                child.IsChecked = select;
                child._isUpdating = false;
            }
            _isUpdating = false;
        }
        else if (!IsFileNode && Parent != null)
        {
            // Пересчитываем состояние родителя
            Parent.RefreshCheckState();
        }

        OnNodeCheckStateChanged?.Invoke(this);
    }

    /// <summary>
    /// Пересчитывает состояние чекбокса файла на основе
    /// состояния ТОЛЬКО ВИДИМЫХ дочерних потоков.
    /// </summary>
    public void RefreshCheckState()
    {
        if (_isUpdating || Children.Count == 0) return;

        var visibleChildren = Children.Where(c => c.IsVisible).ToList();
        if (visibleChildren.Count == 0)
        {
            _isUpdating = true;
            IsChecked = false;
            _isUpdating = false;
            return;
        }

        int selected = 0;
        foreach (ExtractorTreeNode child in visibleChildren)
        {
            if (child.IsChecked == true) selected++;
        }

        _isUpdating = true;
        if (selected == 0)
            IsChecked = false;
        else if (selected == visibleChildren.Count)
            IsChecked = true;
        else
            IsChecked = null; // Tri-state: частичный выбор
        _isUpdating = false;
    }

    /// <summary>
    /// Добавляет дочерний узел потока и устанавливает
    /// обратную ссылку на родителя.
    /// </summary>
    public void AddChild(ExtractorTreeNode child)
    {
        child.Parent = this;
        Children.Add(child);
    }
}
