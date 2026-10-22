using System.Collections.Generic;

namespace Leo.IncForge.Core.Models;

/// <summary>
/// Представляет подробную информацию о видеопотоке.
/// </summary>
public sealed record MediaInfoVideoStream(
    int Index,
    string Codec,
    string CodecLongName,
    string Resolution,
    string AspectRatio,
    string Fps,
    string BitrateFormatted,
    string PixelFormat,
    string ColorSpace,
    string DynamicRange);

/// <summary>
/// Представляет подробную информацию об аудиопотоке.
/// </summary>
public sealed record MediaInfoAudioStream(
    int Index,
    string Codec,
    string CodecLongName,
    string ChannelsFormatted,
    string SampleRateFormatted,
    string BitrateFormatted,
    string Language,
    string Title);

/// <summary>
/// Представляет информацию о потоке субтитров.
/// </summary>
public sealed record MediaInfoSubtitleStream(
    int Index,
    string Codec,
    string Language,
    string Title);

/// <summary>
/// Содержит исчерпывающую информацию о медиафайле и его внутренних потоках.
/// </summary>
public sealed class MediaInfoDetails
{
    /// <summary>
    /// Полный путь к файлу.
    /// </summary>
    public string FilePath { get; init; } = string.Empty;

    /// <summary>
    /// Имя файла с расширением.
    /// </summary>
    public string FileName { get; init; } = string.Empty;

    /// <summary>
    /// Форматированный размер файла (например, "1.45 ГБ").
    /// </summary>
    public string FileSizeFormatted { get; init; } = string.Empty;

    /// <summary>
    /// Наименование формата контейнера (например, "matroska,webm" или "mov,mp4,m4a,3gp,3g2,mj2").
    /// </summary>
    public string FormatName { get; init; } = string.Empty;

    /// <summary>
    /// Форматированная длительность (например, "01:24:15").
    /// </summary>
    public string DurationFormatted { get; init; } = string.Empty;

    /// <summary>
    /// Общий битрейт контейнера (например, "4850 кб/с").
    /// </summary>
    public string OverallBitrateFormatted { get; init; } = string.Empty;

    /// <summary>
    /// Список обнаруженных видеопотоков.
    /// </summary>
    public IReadOnlyList<MediaInfoVideoStream> VideoStreams { get; init; } = [];

    /// <summary>
    /// Список обнаруженных аудиопотоков.
    /// </summary>
    public IReadOnlyList<MediaInfoAudioStream> AudioStreams { get; init; } = [];

    /// <summary>
    /// Список обнаруженных потоков субтитров.
    /// </summary>
    public IReadOnlyList<MediaInfoSubtitleStream> SubtitleStreams { get; init; } = [];

    /// <summary>
    /// Исходный отчёт в формате JSON от ffprobe.
    /// </summary>
    public string RawJsonReport { get; init; } = string.Empty;

    /// <summary>
    /// Сформированный форматированный текстовый отчёт (BBCode/Markdown) для копирования в буфер.
    /// </summary>
    public string FormattedTextReport { get; init; } = string.Empty;
}
