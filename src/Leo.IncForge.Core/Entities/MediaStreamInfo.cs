namespace Leo.IncForge.Core.Entities;

/// <summary>
/// Представляет информацию о потоке внутри медиафайла.
/// </summary>
public sealed class MediaStreamInfo
{
    /// <summary>
    /// Индекс потока.
    /// </summary>
    public int Index { get; init; }

    /// <summary>
    /// Тип потока (video, audio, subtitle, attachment).
    /// </summary>
    public string Type { get; init; } = string.Empty;

    /// <summary>
    /// Имя кодека.
    /// </summary>
    public string Codec { get; init; } = string.Empty;

    public string CodecLongName { get; init; } = string.Empty;

    public string Profile { get; init; } = string.Empty;

    public int Width { get; init; }

    public int Height { get; init; }

    public int Channels { get; init; }

    public string Language { get; init; } = string.Empty;

    public string Filename { get; init; } = string.Empty;

    /// <summary>
    /// Название потока.
    /// </summary>
    public string Title { get; init; } = string.Empty;
}
