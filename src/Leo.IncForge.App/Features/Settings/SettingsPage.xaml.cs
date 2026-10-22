using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Settings;

/// <summary>
/// Страница настроек приложения.
/// Управляет темой оформления, портативным режимом
/// и путём к временным файлам.
/// </summary>
public sealed partial class SettingsPage : Page
{
    /// <summary>
    /// ViewModel страницы настроек.
    /// </summary>
    public SettingsViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="SettingsPage"/>.
    /// </summary>
    public SettingsPage()
    {
        ViewModel = App.Current.Services.GetRequiredService<SettingsViewModel>();
        DataContext = ViewModel;
        InitializeComponent();
    }
}
