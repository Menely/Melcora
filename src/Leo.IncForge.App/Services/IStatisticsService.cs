using System;

namespace Leo.IncForge.App.Services;

/// <summary>
/// Сервис для работы со статистикой приложения (запуски, время работы, обработанные файлы).
/// </summary>
public interface IStatisticsService
{
    /// <summary>
    /// Общее количество запусков инструментов.
    /// </summary>
    int TotalToolLaunches { get; }

    /// <summary>
    /// Общее количество обработанных файлов.
    /// </summary>
    int TotalProcessedFiles { get; }

    /// <summary>
    /// Общее время работы в приложении.
    /// </summary>
    TimeSpan TotalTimeInApp { get; }

    /// <summary>
    /// Регистрирует запуск инструмента, увеличивая счетчик.
    /// </summary>
    void RegisterToolLaunch();

    /// <summary>
    /// Увеличивает количество обработанных файлов.
    /// </summary>
    /// <param name="count">Количество новых обработанных файлов.</param>
    void AddProcessedFiles(int count);

    /// <summary>
    /// Обновляет общее время работы в приложении.
    /// </summary>
    /// <param name="timeSpent">Затраченное время с последнего сохранения.</param>
    void AddTimeInApp(TimeSpan timeSpent);
}
