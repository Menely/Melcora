using System;

using Microsoft.UI.Xaml.Data;

namespace Leo.IncForge.App.Converters;

/// <summary>
/// Преобразует логическое значение в коэффициент непрозрачности.
/// </summary>
/// <remarks>
/// Используется для приглушения незавершённых инструментов на карточках
/// главной страницы, чтобы они читались как отключённые, но оставались
/// видимыми как напоминание о планах.
/// </remarks>
public sealed class BoolToOpacityConverter : IValueConverter
{
    /// <summary>
    /// Непрозрачность при <see langword="true"/>.
    /// </summary>
    public double WhenTrue { get; set; } = 1.0;

    /// <summary>
    /// Непрозрачность при <see langword="false"/>.
    /// </summary>
    public double WhenFalse { get; set; } = 0.5;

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
        return value is double opacity && Math.Abs(opacity - WhenTrue) < 0.001;
    }
}