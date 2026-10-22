namespace Leo.IncForge.Core.Abstractions;

using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;

using Leo.IncForge.Core.Entities;

/// <summary>
/// Базовый контракт для всех кодировщиков медиа и документов.
/// Определяет возможности проверки поддерживаемых форматов и выполнения кодирования.
/// </summary>
public interface IMediaEncoder
{
    /// <summary>
    /// Возвращает список форматов, поддерживаемых кодировщиком.
    /// </summary>
    IReadOnlyList<string> SupportedFormats { get; }

    /// <summary>
    /// Проверяет, поддерживается ли указанный формат данным кодировщиком.
    /// </summary>
    /// <param name="format">Имя целевого формата.</param>
    /// <returns><see langword="true"/>, если формат поддерживается; иначе <see langword="false"/>.</returns>
    bool Supports(string format);

    /// <summary>
    /// Асинхронно выполняет кодирование задания.
    /// </summary>
    /// <param name="job">Параметры задания на конвертацию.</param>
    /// <param name="progress">Приёмник сообщений о ходе выполнения.</param>
    /// <param name="cancellationToken">Токен отмены операции.</param>
    /// <returns>Результат выполнения операции конвертации.</returns>
    Task<ConversionResult> EncodeAsync(
        ConversionJob job,
        IProgress<ConversionProgress> progress,
        CancellationToken cancellationToken);
}
