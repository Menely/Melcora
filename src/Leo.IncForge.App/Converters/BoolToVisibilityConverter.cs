using System;

using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Data;

namespace Leo.IncForge.App.Converters;

/// <summary>
/// Преобразует логическое значение в элемент видимости.
/// </summary>
/// <remarks>
/// Применяется внутри шаблона карточки инструмента.
/// Вариант с триггерами непригоден: <c>DataTrigger</c> в <c>DataTemplate</c>
/// приводит к аварийному завершению XAML-компилятора WinUI 3.
/// </remarks>
public sealed class BoolToVisibilityConverter : IValueConverter
{
    /// <summary>
    /// Значение, возвращаемое для <see langword="true"/>.
    /// </summary>
    public Visibility WhenTrue { get; set; } = Visibility.Visible;

    /// <summary>
    /// Значение, возвращаемое для <see langword="false"/>.
    /// </summary>
    public Visibility WhenFalse { get; set; } = Visibility.Collapsed;

    /// <inheritdoc/>
    public object Convert(object value, Type targetType, object parameter, string language)
    {
        bool flag = value is bool flagValue && flagValue;

        if (parameter is string text && text == "invert")
        {
            flag = !flag;
        }

        return flag ? WhenTrue : WhenFalse;
    }

    /// <inheritdoc/>
    public object ConvertBack(object value, Type targetType, object parameter, string language)
    {
        return value is Visibility visibility && visibility == WhenTrue;
    }
}