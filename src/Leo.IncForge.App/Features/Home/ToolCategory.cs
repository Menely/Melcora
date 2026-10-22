using System.Collections.Generic;
using System.Linq;

namespace Leo.IncForge.App.Features.Home;

/// <summary>
/// Категория инструментов, отображаемая отдельной секцией на главной странице.
/// </summary>
public sealed class ToolCategory
{
    /// <summary>
    /// Идентификатор категории, совпадающий с тегом группы бокового меню.
    /// </summary>
    public required string Tag { get; init; }

    /// <summary>
    /// Название категории для заголовка секции.
    /// </summary>
    public required string Title { get; init; }

    /// <summary>
    /// Глиф иконки категории.
    /// Взят из бокового меню, чтобы одна и та же категория
    /// выглядела одинаково в обоих местах.
    /// </summary>
    public required string Glyph { get; init; }

    /// <summary>
    /// Инструменты категории в порядке объявления.
    /// </summary>
    public required IReadOnlyList<ToolCardItem> Tools { get; init; }

    /// <summary>
    /// Количество реализованных инструментов.
    /// </summary>
    public int AvailableCount => Tools.Count(tool => tool.IsAvailable);

    /// <summary>
    /// Общее количество инструментов категории.
    /// </summary>
    public int TotalCount => Tools.Count;

    /// <summary>
    /// Счётчик готовности в заголовке, например «0 из 2».
    /// </summary>
    public string CounterText => $"{AvailableCount} из {TotalCount}";

    /// <summary>
    /// Признак того, что в категории есть реализованные инструменты.
    /// Заголовок полностью готовой категории выделяется наполнением счётчика.
    /// </summary>
    public bool HasAvailableTools => AvailableCount > 0;
}