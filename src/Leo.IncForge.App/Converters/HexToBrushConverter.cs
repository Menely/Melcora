using System;
using System.Globalization;

using Microsoft.UI.Xaml.Data;
using Microsoft.UI.Xaml.Media;

namespace Leo.IncForge.App.Converters;

/// <summary>
/// Преобразует цвет, заданный строкой вида <c>#RRGGBB</c>, в кисть.
/// </summary>
/// <remarks>
/// Нужен для тонированной подложки под иконкой инструмента: тот же цвет
/// берётся дважды, но с разной прозрачностью — полностью для глифа
/// и полупрозрачный для фона.
/// </remarks>
public sealed class HexToBrushConverter : IValueConverter
{
    /// <summary>
    /// Прозрачность получаемой кисти.
    /// </summary>
    public double Opacity { get; set; } = 1.0;

    /// <inheritdoc/>
    public object Convert(object value, Type targetType, object parameter, string language)
    {
        if (value is string text
            && text.Length == 7
            && text[0] == '#'
            && int.TryParse(text.AsSpan(1), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out int rgb))
        {
            byte red = (byte)(rgb >> 16);
            byte green = (byte)((rgb >> 8) & 0xFF);
            byte blue = (byte)(rgb & 0xFF);

            return new SolidColorBrush(Windows.UI.Color.FromArgb(
                (byte)Math.Round(Opacity * 255),
                red,
                green,
                blue));
        }

        // При некорректном значении показывается нейтральный цвет,
        // а не пустое место или исключение во время отрисовки.
        return new SolidColorBrush(Windows.UI.Color.FromArgb(
            (byte)Math.Round(Opacity * 255),
            0x8C,
            0x8C,
            0x8C));
    }

    /// <inheritdoc/>
    public object ConvertBack(object value, Type targetType, object parameter, string language)
    {
        throw new NotSupportedException("Преобразование кисти обратно в строку не требуется.");
    }
}