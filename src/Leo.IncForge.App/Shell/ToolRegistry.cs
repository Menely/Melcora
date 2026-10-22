using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// Описание инструмента для реестра навигации.
/// Содержит метаданные страницы, заголовок, иконку и параметры отображения.
/// </summary>
/// <param name="Tag">Уникальный строковый идентификатор инструмента.</param>
/// <param name="Title">Отображаемое имя инструмента на русском языке.</param>
/// <param name="IconGlyph">Шестнадцатеричный код иконки шрифта Segoe MDL2 Assets.</param>
/// <param name="PageType">Тип страницы WinUI 3.</param>
/// <param name="IsClosable">Разрешено ли закрывать вкладку (главную страницу закрывать нельзя).</param>
public sealed record ToolDefinition(
    string Tag,
    string Title,
    string IconGlyph,
    Type PageType,
    bool IsClosable = true);

/// <summary>
/// Централизованный реестр инструментов приложения.
/// Исключает дублирование разрозненных switch-выражений для сопоставления тегов,
/// типов страниц, заголовков и глифов иконок.
/// </summary>
public static class ToolRegistry
{
    private static readonly ReadOnlyCollection<ToolDefinition> DefinitionsList = new(
    [
        new("Home", "Главная", "\xE80F", typeof(HomePage), IsClosable: false),
        new("Converter", "Конвертер", "\xE8AB", typeof(ConverterPage)),
        new("Extractor", "Экстрактор", "\xE8C6", typeof(ExtractorPage)),
        new("Downloader", "Загрузчик", "\xE896", typeof(DownloaderPage)),
        new("Transcoder", "Транскодер", "\xE9F5", typeof(TranscoderPage)),
        new("Muxing", "Муксинг", "\xE729", typeof(MuxingPage)),
        new("Downmix", "Даунмикс", "\xE767", typeof(DownmixPage)),
        new("AudioTrim", "Нарезка аудио", "\xE78A", typeof(AudioTrimPage)),
        new("MetadataEditor", "Редактор метаданных", "\xE8EC", typeof(MetadataEditorPage)),
        new("MetadataClear", "Очистка метаданных", "\xE894", typeof(MetadataClearPage)),
        new("Deband", "Удаление полос", "\xE7A8", typeof(DebandPage)),
        new("Resize", "Ресайз", "\xE744", typeof(ResizePage)),
        new("PdfMaster", "PDF мастер", "\xEA90", typeof(PdfMasterPage)),
        new("Settings", "Настройки", "\xE713", typeof(SettingsPage)),
        new("GlobalLogs", "Общие логи", "\xE756", typeof(LogsPage))
    ]);

    private static readonly Dictionary<string, ToolDefinition> ByTag = new(StringComparer.OrdinalIgnoreCase);
    private static readonly Dictionary<Type, ToolDefinition> ByType = new();

    static ToolRegistry()
    {
        foreach (ToolDefinition def in DefinitionsList)
        {
            ByTag[def.Tag] = def;
            ByType[def.PageType] = def;
        }
    }

    /// <summary>
    /// Ищет определение инструмента по уникальному строковому тегу.
    /// </summary>
    public static ToolDefinition? FindByTag(string? tag)
    {
        if (string.IsNullOrWhiteSpace(tag))
        {
            return null;
        }

        return ByTag.TryGetValue(tag, out ToolDefinition? def) ? def : null;
    }

    /// <summary>
    /// Ищет определение инструмента по типу страницы WinUI.
    /// </summary>
    public static ToolDefinition? FindByType(Type? pageType)
    {
        if (pageType is null)
        {
            return null;
        }

        return ByType.TryGetValue(pageType, out ToolDefinition? def) ? def : null;
    }

    /// <summary>
    /// Возвращает все зарегистрированные инструменты.
    /// </summary>
    public static IReadOnlyList<ToolDefinition> All => DefinitionsList;
}
