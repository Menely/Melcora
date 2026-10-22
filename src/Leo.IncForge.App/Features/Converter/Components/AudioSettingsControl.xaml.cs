using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml;

namespace Leo.IncForge.App.Features.Converter.Components;

/// <summary>
/// Представляет панель настроек для конвертации аудиофайлов.
/// Поддерживает форматы: QAAC, WAV, FLAC, OPUS, MP3, ALAC, AC3, EAC3.
/// </summary>
public sealed partial class AudioSettingsControl : UserControl
{
    /// <summary>
    /// Событие, возникающее при изменении выбранного аудиоформата.
    /// Передает имя выбранного формата (например, "QAAC", "WAV" и т.д.).
    /// </summary>
    public event System.EventHandler<string>? AudioFormatChanged;

    /// <summary>
    /// Возвращает имя текущего выбранного аудиоформата.
    /// </summary>
    public string SelectedFormat => (FormatComboBox?.SelectedItem as ComboBoxItem)?.Content?.ToString() ?? string.Empty;

    public AudioSettingsControl()
    {
        this.InitializeComponent();
    }

    /// <summary>
    /// Обрабатывает изменение выбранного формата вывода.
    /// Скрывает все панели настроек, затем показывает только панель,
    /// соответствующую выбранному формату.
    /// </summary>
    private void FormatComboBox_SelectionChanged(
        object sender,
        SelectionChangedEventArgs e)
    {
        // Проверяем инициализацию компонентов во избежание NullReferenceException
        if (QaacQualityPanel is null
            || WavBitDepthPanel is null
            || FlacCompressionPanel is null
            || BitratePanel is null
            || FormatComboBox is null)
        {
            return;
        }

        // Сбрасываем видимость всех панелей настроек
        QaacQualityPanel.Visibility = Visibility.Collapsed;
        WavBitDepthPanel.Visibility = Visibility.Collapsed;
        FlacCompressionPanel.Visibility = Visibility.Collapsed;
        BitratePanel.Visibility = Visibility.Collapsed;

        // Отображаем нужную панель в зависимости от выбранного формата
        switch (FormatComboBox.SelectedIndex)
        {
            case 0: // QAAC — настройка True VBR качества
                QaacQualityPanel.Visibility = Visibility.Visible;
                break;
            case 1: // WAV — выбор разрядности (частота 48kHz задана по умолчанию)
                WavBitDepthPanel.Visibility = Visibility.Visible;
                break;
            case 2: // FLAC — уровень сжатия (48kHz/24-bit задан по умолчанию)
                FlacCompressionPanel.Visibility = Visibility.Visible;
                break;
            case 3: // OPUS — выбор битрейта
            case 4: // MP3 — выбор битрейта
                BitratePanel.Visibility = Visibility.Visible;
                break;
            case 5: // ALAC — нет настраиваемых параметров (лучшие стандарты)
                break;
            case 6: // AC3 — выбор битрейта
            case 7: // EAC3 — выбор битрейта
                BitratePanel.Visibility = Visibility.Visible;
                break;
        }

        // Уведомляем подписчиков об изменении формата
        if (FormatComboBox.SelectedItem is ComboBoxItem selectedItem)
        {
            AudioFormatChanged?.Invoke(this, selectedItem.Content?.ToString() ?? string.Empty);
        }
    }
}
