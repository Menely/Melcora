using System;
using System.IO;
using System.Text;
using System.Text.Json;

using Microsoft.Extensions.Logging;

using Leo.IncForge.Core.Abstractions;

namespace Leo.IncForge.App.Services;

/// <summary>
/// Реализация <see cref="IStatisticsService"/>, использующая локальный JSON-файл
/// для персистентного хранения метрик приложения.
/// </summary>
public sealed class StatisticsService : IStatisticsService
{
    private readonly ILogger<StatisticsService> _logger;

    /// <summary>
    /// Кодировка файла статистики: UTF-8 без маркера порядка байтов.
    /// </summary>
    private static readonly UTF8Encoding Utf8WithoutBom = new(encoderShouldEmitUTF8Identifier: false);
    private readonly string _statisticsFilePath;
    private readonly object _gate = new();

    private StatisticsData _data;

    /// <summary>
    /// Инициализирует новый экземпляр <see cref="StatisticsService"/>
    /// и загружает сохранённую статистику.
    /// </summary>
    public StatisticsService(ILogger<StatisticsService> logger, IAppPaths appPaths)
    {
        _logger = logger;

        string appFolder = appPaths.DataDirectory;

        Directory.CreateDirectory(appFolder);

        _statisticsFilePath = Path.Combine(appFolder, "statistics.json");
        _data = LoadData();
    }

    /// <inheritdoc/>
    public int TotalToolLaunches
    {
        get { lock (_gate) { return _data.TotalToolLaunches; } }
    }

    /// <inheritdoc/>
    public int TotalProcessedFiles
    {
        get { lock (_gate) { return _data.TotalProcessedFiles; } }
    }

    /// <inheritdoc/>
    public TimeSpan TotalTimeInApp
    {
        get { lock (_gate) { return TimeSpan.FromTicks(_data.TotalTimeInAppTicks); } }
    }

    /// <inheritdoc/>
    public void RegisterToolLaunch()
    {
        lock (_gate)
        {
            _data.TotalToolLaunches++;
            SaveData();
        }
    }

    /// <inheritdoc/>
    public void AddProcessedFiles(int count)
    {
        if (count <= 0)
        {
            return;
        }

        lock (_gate)
        {
            _data.TotalProcessedFiles += count;
            SaveData();
        }
    }

    /// <inheritdoc/>
    public void AddTimeInApp(TimeSpan timeSpent)
    {
        if (timeSpent <= TimeSpan.Zero)
        {
            return;
        }

        lock (_gate)
        {
            _data.TotalTimeInAppTicks += timeSpent.Ticks;
            SaveData();
        }
    }

    /// <summary>
    /// Загружает данные из JSON-файла.
    /// </summary>
    private StatisticsData LoadData()
    {
        try
        {
            if (File.Exists(_statisticsFilePath))
            {
                string json = File.ReadAllText(_statisticsFilePath, Utf8WithoutBom);

                return JsonSerializer.Deserialize<StatisticsData>(json) ?? new StatisticsData();
            }
        }
        catch (Exception ex)
        {
            // Повреждённый файл не должен мешать работе приложения:
            // статистика начинается заново, причина попадает в журнал.
            _logger.LogWarning(ex, "Не удалось прочитать файл статистики. Счётчики сброшены.");
        }

        return new StatisticsData();
    }

    /// <summary>
    /// Сохраняет данные через временный файл: сбой питания в середине
    /// записи не приводит к потере файла статистики.
    /// </summary>
    private void SaveData()
    {
        try
        {
            string json = JsonSerializer.Serialize(
                _data,
                new JsonSerializerOptions { WriteIndented = true });

            string tempPath = _statisticsFilePath + ".tmp";
            File.WriteAllText(tempPath, json, Utf8WithoutBom);
            File.Move(tempPath, _statisticsFilePath, overwrite: true);
        }
        catch (Exception ex)
        {
            _logger.LogWarning(ex, "Не удалось сохранить файл статистики.");
        }
    }

    /// <summary>
    /// Данные статистики для сериализации.
    /// </summary>
    private sealed class StatisticsData
    {
        public int TotalToolLaunches { get; set; }

        public int TotalProcessedFiles { get; set; }

        public long TotalTimeInAppTicks { get; set; }
    }
}