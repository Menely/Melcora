namespace Melcora.Infrastructure.Images;

using System.Collections.Generic;

using Microsoft.Extensions.Logging;

using Melcora.Core.Abstractions;

/// <summary>
/// Оркестрирует процесс конвертации изображений.
/// Выбирает подходящий графический кодировщик и последовательно выполняет задания.
/// </summary>
public sealed class ImageConversionService(
    IEnumerable<IImageEncoder> encoders,
    ILogger<ImageConversionService> logger)
    : MediaConversionServiceBase<IImageEncoder>(encoders, logger, "изображения");
