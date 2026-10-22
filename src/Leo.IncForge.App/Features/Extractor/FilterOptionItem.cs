using System;
using CommunityToolkit.Mvvm.ComponentModel;

namespace Leo.IncForge.App.Features.Extractor;

/// <summary>
/// Представляет один элемент в выпадающем списке фильтров (язык, кодек, название).
/// </summary>
public partial class FilterOptionItem : ObservableObject
{
    /// <summary>
    /// Название опции (например, "RUS", "H264").
    /// </summary>
    public string Name { get; }

    [ObservableProperty]
    private bool _isSelected;

    private readonly Action<FilterOptionItem>? _onSelectionChanged;
    private bool _isUpdatingFromCode;

    public FilterOptionItem(string name, bool isSelected = false, Action<FilterOptionItem>? onSelectionChanged = null)
    {
        Name = name;
        _isSelected = isSelected;
        _onSelectionChanged = onSelectionChanged;
    }

    public void SetIsSelectedWithoutNotify(bool value)
    {
        if (IsSelected == value) return;
        _isUpdatingFromCode = true;
        IsSelected = value;
        _isUpdatingFromCode = false;
    }

    partial void OnIsSelectedChanged(bool value)
    {
        if (!_isUpdatingFromCode)
        {
            _onSelectionChanged?.Invoke(this);
        }
    }
}
