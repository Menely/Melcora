using System.Collections.Generic;

namespace Leo.IncForge.Core.Models;

/// <summary>
/// Представляет метаданные анализируемого видео (название, автор, обложка и список форматов).
/// </summary>
public sealed record VideoMetadata(
    string Id,
    string Title,
    string Channel,
    string ViewCount,
    string Duration,
    string ThumbnailUrl,
    IReadOnlyList<VideoFormat> Formats,
    IReadOnlyList<SubtitleFormat> Subtitles);
