namespace Leo.IncForge.Infrastructure.Audio;

using System.Collections.Generic;

using Microsoft.Extensions.Logging;

using Leo.IncForge.Core.Abstractions;

/// <summary>
/// Оркестрирует процесс конвертации аудиофайлов.
/// Выбирает подходящий аудиокодировщик и последовательно выполняет задания.
/// </summary>
public sealed class AudioConversionService(
    IEnumerable<IAudioEncoder> encoders,
    ILogger<AudioConversionService> logger)
    : MediaConversionServiceBase<IAudioEncoder>(encoders, logger, "аудио");
