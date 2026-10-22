namespace Leo.IncForge.Infrastructure.Common;

using System.Globalization;
using System.Text.Json;

/// <summary>
/// Безопасное чтение значений из JSON-отчётов ffprobe.
/// Формат вывода меняется между версиями ffprobe: одно и то же поле может
/// приходить как строкой, так и числом. Методы учитывают оба варианта и никогда
/// не выбрасывают исключения.
/// </summary>
public static class JsonValueHelper
{
    /// <summary>
    /// Читает строковое свойство. Если значение числовое, возвращает его текстовое представление.
    /// </summary>
    /// <param name="element">Корневой элемент объекта.</param>
    /// <param name="propertyName">Имя свойства.</param>
    /// <param name="defaultValue">Значение при отсутствии свойства.</param>
    /// <returns>Значение свойства либо <paramref name="defaultValue"/>.</returns>
    public static string GetString(JsonElement element, string propertyName, string defaultValue = "")
    {
        if (!element.TryGetProperty(propertyName, out JsonElement value))
        {
            return defaultValue;
        }

        return value.ValueKind switch
        {
            JsonValueKind.String => value.GetString() ?? defaultValue,
            JsonValueKind.Number => value.GetRawText(),
            JsonValueKind.True => "true",
            JsonValueKind.False => "false",
            _ => defaultValue
        };
    }

    /// <summary>
    /// Читает целочисленное свойство, принимая как число, так и строковое представление.
    /// </summary>
    /// <param name="element">Корневой элемент объекта.</param>
    /// <param name="propertyName">Имя свойства.</param>
    /// <param name="defaultValue">Значение при отсутствии или некорректном содержимом.</param>
    /// <returns>Значение свойства либо <paramref name="defaultValue"/>.</returns>
    public static int GetInt32(JsonElement element, string propertyName, int defaultValue = 0)
    {
        if (!element.TryGetProperty(propertyName, out JsonElement value))
        {
            return defaultValue;
        }

        switch (value.ValueKind)
        {
            case JsonValueKind.Number when value.TryGetInt32(out int number):
                return number;

            case JsonValueKind.String when int.TryParse(
                value.GetString(),
                NumberStyles.Integer,
                CultureInfo.InvariantCulture,
                out int parsed):
                return parsed;

            default:
                return defaultValue;
        }
    }

    /// <summary>
    /// Читает вещественное свойство, принимая как число, так и строковое представление.
    /// </summary>
    /// <param name="element">Корневой элемент объекта.</param>
    /// <param name="propertyName">Имя свойства.</param>
    /// <param name="defaultValue">Значение при отсутствии или некорректном содержимом.</param>
    /// <returns>Значение свойства либо <paramref name="defaultValue"/>.</returns>
    public static double GetDouble(JsonElement element, string propertyName, double defaultValue = 0)
    {
        if (!element.TryGetProperty(propertyName, out JsonElement value))
        {
            return defaultValue;
        }

        switch (value.ValueKind)
        {
            case JsonValueKind.Number when value.TryGetDouble(out double number):
                return number;

            case JsonValueKind.String when double.TryParse(
                value.GetString(),
                NumberStyles.Float,
                CultureInfo.InvariantCulture,
                out double parsed):
                return parsed;

            default:
                return defaultValue;
        }
    }

    /// <summary>
    /// Читает текстовое значение из объекта тегов (tags) JSON-отчёта ffprobe.
    /// </summary>
    /// <param name="element">Корневой элемент объекта потока.</param>
    /// <param name="tagName">Имя тега (регистр ключей ffprobe не гарантирован).</param>
    /// <returns>Значение тега либо пустая строка.</returns>
    public static string GetTag(JsonElement element, string tagName)
    {
        if (!element.TryGetProperty("tags", out JsonElement tags)
            || tags.ValueKind != JsonValueKind.Object)
        {
            return string.Empty;
        }

        if (tags.TryGetProperty(tagName, out _))
        {
            return GetString(tags, tagName);
        }

        // ffprobe может использовать верхний регистр (TITLE, LANGUAGE).
        foreach (JsonProperty tag in tags.EnumerateObject())
        {
            if (string.Equals(tag.Name, tagName, StringComparison.OrdinalIgnoreCase))
            {
                return tag.Value.ValueKind == JsonValueKind.String
                    ? tag.Value.GetString() ?? string.Empty
                    : tag.Value.GetRawText();
            }
        }

        return string.Empty;
    }
}