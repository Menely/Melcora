using Microsoft.UI.Xaml;

namespace Leo.IncForge.App.Styles;

/// <summary>
/// Словарь ресурсов цветовой палитры и градиентов приложения.
/// Тематические кисти объявлены в ThemeDictionaries и доступны потребителям
/// через {ThemeResource}: значение {StaticResource} вычисляется один раз при
/// загрузке XAML и не обновляется при смене темы.
/// </summary>
public sealed partial class Colors : ResourceDictionary
{
    /// <summary>
    /// Инициализирует новый экземпляр словаря ресурсов <see cref="Colors"/>.
    /// </summary>
    public Colors()
    {
        InitializeComponent();
    }
}
