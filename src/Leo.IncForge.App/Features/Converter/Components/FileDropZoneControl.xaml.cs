using Microsoft.UI.Xaml.Controls;

namespace Leo.IncForge.App.Features.Converter.Components;

/// <summary>
/// Представляет область перетаскивания файлов и папок для конвертера.
/// </summary>
public sealed partial class FileDropZoneControl : UserControl
{
    /// <summary>
    /// Возникает при перетаскивании файлов в зону.
    /// Передает список абсолютных путей к добавленным файлам.
    /// </summary>
    public event EventHandler<IEnumerable<string>>? FilesDropped;

    public FileDropZoneControl()
    {
        this.InitializeComponent();
    }

    private void Grid_DragOver(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        // Позволяем копирование
        e.AcceptedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.Copy;
    }

    private async void Grid_Drop(object sender, Microsoft.UI.Xaml.DragEventArgs e)
    {
        if (e.DataView.Contains(Windows.ApplicationModel.DataTransfer.StandardDataFormats.StorageItems))
        {
            var items = await e.DataView.GetStorageItemsAsync();
            
            // Фильтруем только существующие файлы (исключаем директории)
            var filePaths = items
                .Select(i => i.Path)
                .Where(p => System.IO.File.Exists(p))
                .ToList();

            if (filePaths.Count > 0)
            {
                FilesDropped?.Invoke(this, filePaths);
            }
        }
    }

    /// <summary>
    /// Устанавливает визуальное состояние при наведении курсора (Hover State).
    /// </summary>
    public void SetHoverState(bool isHovered)
    {
        if (isHovered)
        {
            DropBorder.Stroke = new Microsoft.UI.Xaml.Media.SolidColorBrush(Windows.UI.Color.FromArgb(255, 139, 92, 246));
            DropBorder.Fill = new Microsoft.UI.Xaml.Media.SolidColorBrush(Windows.UI.Color.FromArgb(32, 139, 92, 246));
        }
        else
        {
            DropBorder.Stroke = new Microsoft.UI.Xaml.Media.SolidColorBrush(Windows.UI.Color.FromArgb(153, 99, 102, 241));
            DropBorder.Fill = new Microsoft.UI.Xaml.Media.SolidColorBrush(Windows.UI.Color.FromArgb(8, 255, 255, 255));
        }
    }
}
