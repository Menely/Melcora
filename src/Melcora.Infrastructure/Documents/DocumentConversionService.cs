namespace Melcora.Infrastructure.Documents;

using System.Collections.Generic;

using Microsoft.Extensions.Logging;

using Melcora.Core.Abstractions;

/// <summary>
/// Оркестрирует процесс конвертации документов.
/// Выбирает подходящий документный кодировщик и последовательно выполняет задания.
/// </summary>
public sealed class DocumentConversionService(
    IEnumerable<IDocumentEncoder> encoders,
    ILogger<DocumentConversionService> logger)
    : MediaConversionServiceBase<IDocumentEncoder>(encoders, logger, "документы");
