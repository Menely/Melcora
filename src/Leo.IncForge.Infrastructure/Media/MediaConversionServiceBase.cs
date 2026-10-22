namespace Leo.IncForge.Infrastructure.Media;

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;

using Microsoft.Extensions.Logging;

using Leo.IncForge.Core.Abstractions;
using Leo.IncForge.Core.Entities;

/// <summary>
/// Базовый класс для сервисов конвертации медиа и документов.
/// Инкапсулирует общую логику последовательной обработки очереди заданий,
/// маршрутизации на подходящий кодировщик и агрегации прогресса.
/// </summary>
/// <typeparam name="TEncoder">Тип кодировщика, реализующий <see cref="IMediaEncoder"/>.</typeparam>
public abstract class MediaConversionServiceBase<TEncoder>
    where TEncoder : class, IMediaEncoder
{
    private readonly IReadOnlyList<TEncoder> _encoders;
    private readonly ILogger _logger;
    private readonly string _categoryName;

    /// <summary>
    /// Инициализирует базовый сервис конвертации.
    /// </summary>
    /// <param name="encoders">Коллекция доступных кодировщиков.</param>
    /// <param name="logger">Журнал для записи хода операций.</param>
    /// <param name="categoryName">Название категории медиа для журнала.</param>
    protected MediaConversionServiceBase(
        IEnumerable<TEncoder> encoders,
        ILogger logger,
        string categoryName)
    {
        _encoders = encoders.ToList().AsReadOnly();
        _logger = logger;
        _categoryName = categoryName;
    }

    /// <summary>
    /// Асинхронно выполняет конвертацию списка заданий.
    /// Задания выполняются строго последовательно для стабильности внешних процессов.
    /// </summary>
    /// <param name="jobs">Список заданий на конвертацию.</param>
    /// <param name="progress">Получатель уведомлений о прогрессе.</param>
    /// <param name="cancellationToken">Токен отмены операции.</param>
    /// <returns>Список результатов для каждого задания.</returns>
    public async Task<IReadOnlyList<ConversionResult>> ConvertAsync(
        IReadOnlyList<ConversionJob> jobs,
        IProgress<ConversionProgress> progress,
        CancellationToken cancellationToken)
    {
        _logger.LogInformation(
            "Начало конвертации очереди ({Category}). Количество заданий: {Count}",
            _categoryName,
            jobs.Count);

        List<ConversionResult> results = new(jobs.Count);
        int completedCount = 0;

        foreach (ConversionJob job in jobs)
        {
            cancellationToken.ThrowIfCancellationRequested();

            ConversionResult result = await ProcessSingleJobAsync(
                job,
                completedCount,
                jobs.Count,
                progress,
                cancellationToken).ConfigureAwait(false);

            results.Add(result);
            completedCount++;
        }

        _logger.LogInformation(
            "Конвертация очереди ({Category}) завершена. Успешно: {Ok}, Ошибок: {Err}",
            _categoryName,
            results.Count(r => r.IsSuccess),
            results.Count(r => !r.IsSuccess));

        return results.AsReadOnly();
    }

    /// <summary>
    /// Обрабатывает одно задание конвертации, отслеживая ошибки и отмену.
    /// </summary>
    private async Task<ConversionResult> ProcessSingleJobAsync(
        ConversionJob job,
        int completedCount,
        int totalJobs,
        IProgress<ConversionProgress> progress,
        CancellationToken cancellationToken)
    {
        _logger.LogInformation(
            "Обработка задания {Current}/{Total}. Формат: {Format}, Файл: {File}",
            completedCount + 1,
            totalJobs,
            job.TargetFormat,
            Path.GetFileName(job.InputFilePath));

        TEncoder? encoder = FindEncoder(job.TargetFormat);

        if (encoder is null)
        {
            _logger.LogError(
                "Не найден кодировщик для формата '{Format}'. Задание пропущено.",
                job.TargetFormat);

            return ConversionResult.Failure(
                job.Id,
                $"Кодировщик для формата '{job.TargetFormat}' не зарегистрирован.",
                TimeSpan.Zero);
        }

        var wrappedProgress = new Progress<ConversionProgress>(p =>
        {
            progress.Report(p with
            {
                CompletedJobs = completedCount,
                TotalJobs = totalJobs
            });
        });

        try
        {
            return await encoder.EncodeAsync(
                job,
                wrappedProgress,
                cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            _logger.LogWarning(
                "Конвертация прервана пользователем. Обработано: {Count}/{Total}",
                completedCount,
                totalJobs);
            throw;
        }
        catch (Exception ex)
        {
            _logger.LogError(
                ex,
                "Необработанная ошибка при конвертации файла: {File}",
                Path.GetFileName(job.InputFilePath));

            return ConversionResult.Failure(
                job.Id,
                ex.Message,
                TimeSpan.Zero);
        }
    }

    /// <summary>
    /// Находит первый кодировщик, поддерживающий указанный формат.
    /// </summary>
    private TEncoder? FindEncoder(string format)
        => _encoders.FirstOrDefault(e => e.Supports(format));
}
