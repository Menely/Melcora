using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Linq;
using System.Runtime.CompilerServices;

namespace Leo.IncForge.Core.Models;

public class VideoFormatGroup : INotifyPropertyChanged
{
    private string _quality = string.Empty;
    public string Quality
    {
        get => _quality;
        set => SetProperty(ref _quality, value);
    }

    private bool _isSeparator;
    public bool IsSeparator
    {
        get => _isSeparator;
        set
        {
            if (SetProperty(ref _isSeparator, value))
            {
                OnPropertyChanged(nameof(IsDataVisible));
            }
        }
    }

    public bool IsDataVisible => !IsSeparator;

    public ObservableCollection<VideoFormat> Formats { get; } = new();

    private VideoFormat? _selectedFormat;
    public VideoFormat? SelectedFormat
    {
        get => _selectedFormat;
        set
        {
            if (value == null && _selectedFormat != null) return; // Защита от сброса при виртуализации ListView

            if (SetProperty(ref _selectedFormat, value))
            {
                OnPropertyChanged(nameof(Extension));
                OnPropertyChanged(nameof(Resolution));
                OnPropertyChanged(nameof(FileSize));
                OnPropertyChanged(nameof(VideoCodec));
                OnPropertyChanged(nameof(AudioStatus));
                OnPropertyChanged(nameof(Fps));
                OnPropertyChanged(nameof(Bitrate));
            }
        }
    }

    private bool _isSelected;
    public bool IsSelected
    {
        get => _isSelected;
        set => SetProperty(ref _isSelected, value);
    }

    public string Extension => SelectedFormat?.Extension ?? "";
    public string Resolution => SelectedFormat?.Resolution ?? "";
    public string FileSize => SelectedFormat?.FileSize ?? "";
    public string VideoCodec => SelectedFormat?.VideoCodec ?? "";
    public string AudioStatus => SelectedFormat?.AudioStatus ?? "";
    public string Fps => SelectedFormat?.Fps ?? "";
    public string Bitrate => SelectedFormat?.Bitrate ?? "";

    public VideoFormatGroup(string quality, System.Collections.Generic.IEnumerable<VideoFormat> formats, bool preferM4a = false)
    {
        Quality = quality;

        var sortedFormats = preferM4a
            ? formats.OrderByDescending(f => f.Language.StartsWith("ru", System.StringComparison.OrdinalIgnoreCase)).ToList()
            : formats.ToList();

        foreach (var f in sortedFormats)
        {
            Formats.Add(f);
        }

        if (preferM4a)
        {
            SelectedFormat = Formats.FirstOrDefault(f => f.Language.StartsWith("ru", System.StringComparison.OrdinalIgnoreCase)) ?? Formats.FirstOrDefault(f => f.Extension == "m4a") ?? Formats.FirstOrDefault();
        }
        else
        {
            SelectedFormat = Formats.FirstOrDefault(f => f.Extension == "mp4") ?? Formats.FirstOrDefault();
        }
    }

    public event PropertyChangedEventHandler? PropertyChanged;

    protected bool SetProperty<T>(ref T field, T value, [CallerMemberName] string? propertyName = null)
    {
        if (System.Collections.Generic.EqualityComparer<T>.Default.Equals(field, value)) return false;
        field = value;
        OnPropertyChanged(propertyName);
        return true;
    }

    protected void OnPropertyChanged([CallerMemberName] string? propertyName = null)
    {
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(propertyName));
    }
}
