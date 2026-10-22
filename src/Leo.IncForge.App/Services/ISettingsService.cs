namespace Leo.IncForge.App.Services;

/// <summary>
/// Сервис управления настройками приложения.
/// </summary>
public interface ISettingsService
{
    /// <summary>
    /// Индекс темы оформления: 0 — светлая, 1 — тёмная, 2 — как в системе.
    /// </summary>
    int SelectedThemeIndex { get; set; }

    /// <summary>
    /// Путь к временному каталогу работы программы.
    /// </summary>
    string TempDirectoryPath { get; set; }

    /// <summary>
    /// Индекс эффекта фона окна:
    /// 0 — Mica BaseAlt, 1 — Mica Base, 2 — Acrylic, 3 — Без эффектов (Однотонный).
    /// </summary>
    int SelectedBackdropIndex { get; set; }

    /// <summary>
    /// Название программы, выводимое в интерфейсе.
    /// </summary>
    string AppName { get; set; }

    int VideoFormatIndex { get; set; }

    int VideoAudioCopyIndex { get; set; }

    int AudioFormatIndex { get; set; }

    int QaacQualityIndex { get; set; }

    int DocumentFormatIndex { get; set; }

    int PhotoFormatIndex { get; set; }

    int PhotoQualityIndex { get; set; }

    bool IsWebpLossless { get; set; }

    int DownloadTypeIndex { get; set; }

    int DownloadQualityIndex { get; set; }

    int DownloadAudioFormatIndex { get; set; }

    bool UseBrowserCookies { get; set; }

    int SelectedBrowserIndex { get; set; }

    bool EmbedMetadata { get; set; }

    bool IsAuthEnabled { get; set; }

    /// <summary>
    /// Настройки инструмента «Экстрактор».
    /// </summary>
    bool ExtractVideo { get; set; }

    bool ExtractAudio { get; set; }

    bool ExtractSubtitles { get; set; }

    bool ExtractFonts { get; set; }

    bool PackToContainers { get; set; }

    bool CreateSubfolder { get; set; }

    /// <summary>
    /// Сохранённая ширина окна в пикселях.
    /// </summary>
    int WindowWidth { get; set; }

    /// <summary>
    /// Сохранённая высота окна в пикселях.
    /// </summary>
    int WindowHeight { get; set; }

    /// <summary>
    /// Сохранённое горизонтальное положение окна. -1 означает «не задано».
    /// </summary>
    int WindowX { get; set; }

    /// <summary>
    /// Сохранённое вертикальное положение окна. -1 означает «не задано».
    /// </summary>
    int WindowY { get; set; }

    /// <summary>
    /// Каталог хранения данных приложения.
    /// </summary>
    string DataDirectory { get; }

    /// <summary>
    /// Сохраняет настройки в файл.
    /// </summary>
    void Save();

    /// <summary>
    /// Загружает настройки из файла.
    /// </summary>
    void Load();
}