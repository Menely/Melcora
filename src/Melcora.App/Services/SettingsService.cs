using System;
using System.IO;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

using Microsoft.Extensions.Logging;

using Melcora.Core.Abstractions;

namespace Melcora.App.Services;

/// <summary>
/// Реализация сервиса настроек с сериализацией в JSON.
///
/// Хранение: каталог программы, рядом с исполняемым файлом.
/// Программа портативная: переключателя режима хранения нет намеренно.
/// Переносить данные вручную не требуется — папка переносится целиком.
/// Если каталог недоступен для записи (например, программа запущена из
/// Program Files), это фиксируется в журнале, а не обходится молчаливым
/// переносом данных в другое место.
/// </summary>
public sealed class SettingsService : ISettingsService
{
    /// <summary>
    /// Имя файла с настройками.
    /// </summary>
    private const string FileName = "settings.json";

    /// <summary>
    /// Название программы по умолчанию.
    /// </summary>
    public const string DefaultAppName = "Melcora";

    /// <summary>
    /// Текущая версия схемы настроек. Используется при миграции файла.
    /// </summary>
    private const int CurrentSchemaVersion = 3;

    /// <summary>
    /// Кодировка файла настроек: UTF-8 без маркера порядка байтов.
    /// </summary>
    private static readonly UTF8Encoding Utf8WithoutBom = new(encoderShouldEmitUTF8Identifier: false);

    private readonly ILogger<SettingsService> _logger;
    private readonly string _settingsFilePath;
    private readonly object _gate = new();

    private SettingsData _data = new();
    private string _tempDirectoryPath;

    /// <summary>
    /// Инициализирует экземпляр <see cref="SettingsService"/> и загружает настройки.
    /// </summary>
    public SettingsService(ILogger<SettingsService> logger, IAppPaths appPaths)
    {
        _logger = logger;

        _settingsFilePath = Path.Combine(appPaths.DataDirectory, FileName);
        _tempDirectoryPath = appPaths.TempDirectory;

        Load();
    }

    /// <inheritdoc />
    public int SelectedThemeIndex
    {
        get => _data.SelectedThemeIndex;
        set => _data.SelectedThemeIndex = Math.Clamp(value, 0, 2);
    }

    /// <inheritdoc />
    public string TempDirectoryPath
    {
        get => _tempDirectoryPath;
        set => _tempDirectoryPath = value;
    }

    /// <inheritdoc />
    public int SelectedBackdropIndex
    {
        get => _data.SelectedBackdropIndex;
        set => _data.SelectedBackdropIndex = Math.Clamp(value, 0, 3);
    }

    /// <summary>
    /// Название программы, выводимое в интерфейсе.
    /// </summary>
    /// <remarks>
    /// Пустое значение и одни пробелы недопустимы: без названия заголовок
    /// окна и блок на главной странице оказываются пустыми. В таком случае
    /// сохраняется <see cref="DefaultAppName"/>.
    /// </remarks>
    public string AppName
    {
        get => _data.AppName;
        set
        {
            string candidate = value?.Trim() ?? string.Empty;

            _data.AppName = candidate.Length == 0 ? DefaultAppName : candidate;
        }
    }

    /// <inheritdoc />
    public int VideoFormatIndex
    {
        get => _data.VideoFormatIndex;
        set => _data.VideoFormatIndex = value;
    }

    /// <inheritdoc />
    public int VideoAudioCopyIndex
    {
        get => _data.VideoAudioCopyIndex;
        set => _data.VideoAudioCopyIndex = value;
    }

    /// <inheritdoc />
    public int AudioFormatIndex
    {
        get => _data.AudioFormatIndex;
        set => _data.AudioFormatIndex = value;
    }

    /// <inheritdoc />
    public int QaacQualityIndex
    {
        get => _data.QaacQualityIndex;
        set => _data.QaacQualityIndex = value;
    }

    /// <inheritdoc />
    public int DocumentFormatIndex
    {
        get => _data.DocumentFormatIndex;
        set => _data.DocumentFormatIndex = value;
    }

    /// <inheritdoc />
    public int PhotoFormatIndex
    {
        get => _data.PhotoFormatIndex;
        set => _data.PhotoFormatIndex = value;
    }

    /// <inheritdoc />
    public int PhotoQualityIndex
    {
        get => _data.PhotoQualityIndex;
        set => _data.PhotoQualityIndex = value;
    }

    /// <inheritdoc />
    public bool IsWebpLossless
    {
        get => _data.IsWebpLossless;
        set => _data.IsWebpLossless = value;
    }

    /// <inheritdoc />
    public int DownloadTypeIndex
    {
        get => _data.DownloadTypeIndex;
        set => _data.DownloadTypeIndex = value;
    }

    /// <inheritdoc />
    public int DownloadQualityIndex
    {
        get => _data.DownloadQualityIndex;
        set => _data.DownloadQualityIndex = value;
    }

    /// <inheritdoc />
    public int DownloadAudioFormatIndex
    {
        get => _data.DownloadAudioFormatIndex;
        set => _data.DownloadAudioFormatIndex = value;
    }

    /// <inheritdoc />
    public bool UseBrowserCookies
    {
        get => _data.UseBrowserCookies;
        set => _data.UseBrowserCookies = value;
    }

    /// <inheritdoc />
    public int SelectedBrowserIndex
    {
        get => _data.SelectedBrowserIndex;
        set => _data.SelectedBrowserIndex = value;
    }

    /// <inheritdoc />
    public bool EmbedMetadata
    {
        get => _data.EmbedMetadata;
        set => _data.EmbedMetadata = value;
    }

    /// <inheritdoc />
    public bool IsAuthEnabled
    {
        get => _data.IsAuthEnabled;
        set => _data.IsAuthEnabled = value;
    }

    /// <inheritdoc />
    public bool ExtractVideo
    {
        get => _data.ExtractVideo;
        set => _data.ExtractVideo = value;
    }

    /// <inheritdoc />
    public bool ExtractAudio
    {
        get => _data.ExtractAudio;
        set => _data.ExtractAudio = value;
    }

    /// <inheritdoc />
    public bool ExtractSubtitles
    {
        get => _data.ExtractSubtitles;
        set => _data.ExtractSubtitles = value;
    }

    /// <inheritdoc />
    public bool ExtractFonts
    {
        get => _data.ExtractFonts;
        set => _data.ExtractFonts = value;
    }

    /// <inheritdoc />
    public bool PackToContainers
    {
        get => _data.PackToContainers;
        set => _data.PackToContainers = value;
    }

    /// <inheritdoc />
    public bool CreateSubfolder
    {
        get => _data.CreateSubfolder;
        set => _data.CreateSubfolder = value;
    }

    /// <inheritdoc />
    public int WindowWidth
    {
        get => _data.WindowWidth;
        set => _data.WindowWidth = value;
    }

    /// <inheritdoc />
    public int WindowHeight
    {
        get => _data.WindowHeight;
        set => _data.WindowHeight = value;
    }

    /// <inheritdoc />
    public int WindowX
    {
        get => _data.WindowX;
        set => _data.WindowX = value;
    }

    /// <inheritdoc />
    public int WindowY
    {
        get => _data.WindowY;
        set => _data.WindowY = value;
    }

    /// <inheritdoc />
    public string DataDirectory => Path.GetDirectoryName(_settingsFilePath) ?? AppContext.BaseDirectory;

    /// <inheritdoc />
    public void Load()
    {
        try
        {
            if (!File.Exists(_settingsFilePath))
            {
                return;
            }

            string json = File.ReadAllText(_settingsFilePath, Utf8WithoutBom);
            SettingsData? loadedData = JsonSerializer.Deserialize<SettingsData>(json);

            if (loadedData is null)
            {
                return;
            }

            lock (_gate)
            {
                _data = loadedData;
                MigrateInPlace(_data);
                SanitizeInPlace(_data);
            }
        }
        catch (Exception ex)
        {
            // Повреждённый файл не приводит к аварии: приложение стартует
            // с настройками по умолчанию, а исходный файл сохраняется для разбора.
            _logger.LogError(ex, "Ошибка при загрузке файла настроек. Применены значения по умолчанию.");

            TryBackupCorruptedFile();
        }
    }

    /// <inheritdoc />
    public void Save()    {
        try
        {
            SettingsData snapshot;
            lock (_gate)
            {
                _data.SchemaVersion = CurrentSchemaVersion;
                snapshot = _data;
            }

            string? directory = Path.GetDirectoryName(_settingsFilePath);
            if (!string.IsNullOrEmpty(directory))
            {
                Directory.CreateDirectory(directory);
            }

            string json = JsonSerializer.Serialize(snapshot, new JsonSerializerOptions { WriteIndented = true });

            // Запись через временный файл исключает ситуацию, когда сбой питания
            // или снятие питания в середине записи оставляет обрезанный файл.
            string tempPath = _settingsFilePath + ".tmp";
            File.WriteAllText(tempPath, json, Utf8WithoutBom);
            File.Move(tempPath, _settingsFilePath, overwrite: true);
        }
        catch (Exception ex)
        {
            _logger.LogError(ex, "Ошибка при сохранении файла настроек.");
        }
    }

    /// <summary>
    /// Приводит загруженные данные к текущей схеме.
    /// </summary>
    private static void MigrateInPlace(SettingsData data)
    {
        if (data.SchemaVersion < 1)
        {
            // Версия 1 — базовая схема. Значения, отсутствующие в файле,
            // сохраняют значения по умолчанию, объявленные в SettingsData.
            data.SchemaVersion = 1;
        }

        if (data.SchemaVersion < 2)
        {
            // Версия 2 — добавлено название программы. У прежних установок
            // поле отсутствует, поэтому остаётся значение по умолчанию.
            data.SchemaVersion = 2;
        }

        if (data.SchemaVersion < 3)
        {
            // Прежние стандартные названия заменяются, пользовательские сохраняются.
            string previousName = data.AppName?.Trim() ?? string.Empty;
            if (previousName.Equals("Anvil", StringComparison.OrdinalIgnoreCase)
                || previousName.Equals("Leo IncForge", StringComparison.OrdinalIgnoreCase)
                || previousName.Equals("Leo_IncForge", StringComparison.OrdinalIgnoreCase)
                || previousName.Equals("Leo.IncForge", StringComparison.OrdinalIgnoreCase))
            {
                data.AppName = DefaultAppName;
            }

            data.SchemaVersion = 3;
        }
    }

    /// <summary>
    /// Приводит загруженные значения к допустимым диапазонам.
    /// </summary>
    /// <remarks>
    /// Файл настроек может быть повреждён или отредактирован вручную, поэтому
    /// значения, задающие тему и материал окна, проверяются сразу после
    /// чтения. Без проверки индекс материала мог бы выйти за пределы списка
    /// доступных эффектов.
    /// </remarks>
    private static void SanitizeInPlace(SettingsData data)
    {
        data.SelectedThemeIndex = Math.Clamp(data.SelectedThemeIndex, 0, 2);
        data.SelectedBackdropIndex = Math.Clamp(data.SelectedBackdropIndex, 0, 3);
    }

    /// <summary>
    /// Сохраняет повреждённый файл настроек под другим именем для разбора.
    /// </summary>
    private void TryBackupCorruptedFile()
    {
        try
        {
            if (File.Exists(_settingsFilePath))
            {
                File.Move(
                    _settingsFilePath,
                    _settingsFilePath + $".broken-{DateTime.Now:yyyyMMdd-HHmmss}",
                    overwrite: true);
            }
        }
        catch (Exception ex)
        {
            _logger.LogWarning(ex, "Резервная копия файла настроек не создана.");
        }
    }

    /// <summary>
    /// Данные настроек, сохраняемые в JSON.
    /// </summary>
    private sealed class SettingsData
    {
        /// <summary>
        /// Версия схемы для миграции. Отсутствующее поле означает старую схему;
        /// текущая версия устанавливается при сохранении.
        /// </summary>
        [JsonPropertyOrder(-100)]
        public int SchemaVersion { get; set; }

        /// <summary>
        /// Название программы, выводимое в интерфейсе.
        /// </summary>
        public string AppName { get; set; } = DefaultAppName;

        public int SelectedThemeIndex { get; set; } = 2;
        public int SelectedBackdropIndex { get; set; }

        public int VideoFormatIndex { get; set; }
        public int VideoAudioCopyIndex { get; set; }
        public int AudioFormatIndex { get; set; }
        public int QaacQualityIndex { get; set; } = 2;
        public int DocumentFormatIndex { get; set; }
        public int PhotoFormatIndex { get; set; }
        public int PhotoQualityIndex { get; set; } = 2;
        public bool IsWebpLossless { get; set; }

        public int DownloadTypeIndex { get; set; }
        public int DownloadQualityIndex { get; set; }
        public int DownloadAudioFormatIndex { get; set; }
        public bool UseBrowserCookies { get; set; }
        public int SelectedBrowserIndex { get; set; }
        public bool EmbedMetadata { get; set; } = true;
        public bool IsAuthEnabled { get; set; }

        public bool ExtractVideo { get; set; } = true;
        public bool ExtractAudio { get; set; } = true;
        public bool ExtractSubtitles { get; set; } = true;
        public bool ExtractFonts { get; set; } = true;
        public bool PackToContainers { get; set; }
        public bool CreateSubfolder { get; set; } = true;

        public int WindowWidth { get; set; }
        public int WindowHeight { get; set; }
        public int WindowX { get; set; } = -1;
        public int WindowY { get; set; } = -1;
    }
}
