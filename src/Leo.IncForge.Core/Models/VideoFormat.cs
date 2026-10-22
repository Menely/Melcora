namespace Leo.IncForge.Core.Models;

/// <summary>
/// Представляет формат медиафайла, доступный для загрузки (разрешение, битрейт, кодек).
/// </summary>
public sealed class VideoFormat
{
    public string FormatId { get; set; } = string.Empty;
    public string Extension { get; set; } = string.Empty;
    public string Resolution { get; set; } = string.Empty;
    public string FileSize { get; set; } = string.Empty;
    public string VideoCodec { get; set; } = string.Empty;
    public string AudioCodec { get; set; } = string.Empty;
    public string Fps { get; set; } = string.Empty;
    public string Note { get; set; } = string.Empty;
    public string AudioStatus { get; set; } = string.Empty;
    public string Hdr { get; set; } = "SDR";
    public string Bitrate { get; set; } = string.Empty;
    public string Language { get; set; } = string.Empty;

    public VideoFormat() { }

    public VideoFormat(
        string formatId,
        string extension,
        string resolution,
        string fileSize,
        string videoCodec,
        string audioCodec,
        string fps,
        string note,
        string audioStatus,
        string hdr,
        string bitrate,
        string language = "")
    {
        FormatId = formatId;
        Extension = extension;
        Resolution = resolution;
        FileSize = fileSize;
        VideoCodec = videoCodec;
        AudioCodec = audioCodec;
        Fps = fps;
        Note = note;
        AudioStatus = audioStatus;
        Hdr = hdr;
        Bitrate = bitrate;
        Language = language;
    }
}
