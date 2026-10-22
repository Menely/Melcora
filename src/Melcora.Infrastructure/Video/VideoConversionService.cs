namespace Melcora.Infrastructure.Video;

using System.Collections.Generic;

using Microsoft.Extensions.Logging;

using Melcora.Core.Abstractions;

/// <summary>
/// Оркестрирует процесс конвертации видеофайлов.
/// Выбирает подходящий видеокодировщик и последовательно выполняет задания.
/// </summary>
public sealed class VideoConversionService(
    IEnumerable<IVideoEncoder> encoders,
    ILogger<VideoConversionService> logger)
    : MediaConversionServiceBase<IVideoEncoder>(encoders, logger, "видео");
