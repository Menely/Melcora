using CommunityToolkit.Mvvm.ComponentModel;
using Leo.IncForge.Core.Entities;

namespace Leo.IncForge.App.Features.Extractor;

/// <summary>
/// Представляет один медиапоток для отображения в UI.
/// </summary>
public partial class MediaStreamItem : ObservableObject
{
    [ObservableProperty]
    private bool _isSelected = true;

    /// <summary>
    /// Иконка для отображения.
    /// </summary>
    public string IconGlyph { get; }

    /// <summary>
    /// Основной текст для отображения (сформатированный).
    /// </summary>
    public string DisplayText { get; }

    public MediaStreamItem(MediaStreamInfo info)
    {
        IconGlyph = info.Type switch
        {
            "video" => "\uE714",
            "audio" => "\uE8D6",
            "subtitle" => "\uED1E",
            "attachment" => "\uE8D2",
            _ => "\uE8A5"
        };

        var parts = new System.Collections.Generic.List<string>();

        string typeName = info.Type switch
        {
            "video" => "Видео",
            "audio" => "Аудио",
            "subtitle" => "Субтитры",
            "attachment" => "Шрифт", // attachments в матрешке обычно шрифты
            _ => "Поток"
        };
        parts.Add($"{typeName} #{info.Index}");

        if (!string.IsNullOrEmpty(info.Codec))
        {
            string codecUpper = info.Codec.ToUpperInvariant();
            if (codecUpper == "H264") codecUpper = "AVC/H.264/MPEG-4P10";
            if (codecUpper == "HEVC") codecUpper = "HEVC/H.265";
            
            if (info.Type == "attachment" && !string.IsNullOrEmpty(info.Filename))
            {
                parts.Add(info.Filename);
            }
            else if (info.Type != "attachment")
            {
                parts.Add(codecUpper);
            }
        }

        if (info.Type == "video" && info.Width > 0 && info.Height > 0)
        {
            parts.Add($"{info.Width}x{info.Height}");
        }

        if (info.Type == "audio" && info.Channels > 0)
        {
            parts.Add($"{info.Channels} ch");
        }

        if (!string.IsNullOrEmpty(info.Language) && info.Type != "video" && info.Type != "attachment")
        {
            parts.Add(info.Language.ToUpperInvariant());
        }

        if (!string.IsNullOrEmpty(info.Title))
        {
            parts.Add($"\"{info.Title}\"");
        }

        DisplayText = string.Join(" • ", parts);
    }
}
