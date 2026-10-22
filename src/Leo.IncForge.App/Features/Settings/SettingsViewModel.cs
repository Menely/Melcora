using Leo.IncForge.App.Services;

namespace Leo.IncForge.App.Features.Settings;

/// <summary>
/// ViewModel страницы настроек приложения.
/// Управляет выбором темы оформления,
/// эффектом фона и портативным режимом.
/// </summary>
public partial class SettingsViewModel : ViewModelBase
{
    private readonly ISettingsService _settingsService;

    [ObservableProperty]
    private int _selectedThemeIndex;

    [ObservableProperty]
    private string _tempDirectoryPath;

    [ObservableProperty]
    private int _selectedBackdropIndex;

    [ObservableProperty]
    private string _appName = string.Empty;

    [ObservableProperty]
    private bool _isFeedbackVisible;

    [ObservableProperty]
    private Microsoft.UI.Xaml.Controls.InfoBarSeverity _feedbackSeverity = Microsoft.UI.Xaml.Controls.InfoBarSeverity.Informational;

    [ObservableProperty]
    private string _feedbackTitle = string.Empty;

    [ObservableProperty]
    private string _feedbackMessage = string.Empty;

    /// <summary>
    /// Текущая версия приложения.
    /// </summary>
    public string AppVersion => "v0.0.1";

    public SettingsViewModel(ISettingsService settingsService)
    {
        _settingsService = settingsService;
        
        // Отключаем обработку On...Changed на этапе инициализации
        _selectedThemeIndex = _settingsService.SelectedThemeIndex;
        _tempDirectoryPath = _settingsService.TempDirectoryPath;
        _selectedBackdropIndex = _settingsService.SelectedBackdropIndex;
        _appName = _settingsService.AppName;
    }

    partial void OnSelectedThemeIndexChanged(int value)
    {
        _settingsService.SelectedThemeIndex = value;
        _settingsService.Save();

        App.Current.ApplyTheme(value);
    }

    partial void OnTempDirectoryPathChanged(string value)
    {
        _settingsService.TempDirectoryPath = value;
        _settingsService.Save();
    }

    partial void OnSelectedBackdropIndexChanged(int value)
    {
        _settingsService.SelectedBackdropIndex = value;
        _settingsService.Save();

        App.Current.SetBackdrop(value);
    }

    partial void OnAppNameChanged(string value)
    {
        _settingsService.AppName = value;
        _settingsService.Save();

        App.Current.ApplyAppTitle();
    }

    [CommunityToolkit.Mvvm.Input.RelayCommand]
    private void ClearCache()
    {
        int deletedFiles = 0;
        int failedToDelete = 0;
        
        try
        {
            // 1. Очистка временной папки
            if (System.IO.Directory.Exists(TempDirectoryPath))
            {
                string[] tempFiles = System.IO.Directory.GetFiles(TempDirectoryPath);
                foreach (var file in tempFiles)
                {
                    try { System.IO.File.Delete(file); deletedFiles++; }
                    catch { failedToDelete++; }
                }
            }

            // 2. Очистка логов
            string logDir = LogService.GetLogsDirectory();
            if (System.IO.Directory.Exists(logDir))
            {
                string[] logFiles = System.IO.Directory.GetFiles(logDir);
                foreach (var file in logFiles)
                {
                    try
                    {
                        if (System.IO.Path.GetFileName(file).Equals("app.log", System.StringComparison.OrdinalIgnoreCase))
                        {
                            // Активный лог просто очищаем, чтобы не получить ошибку блокировки
                            System.IO.File.WriteAllText(
                                file,
                                string.Empty,
                                new System.Text.UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
                            deletedFiles++;
                        }
                        else
                        {
                            // Архивные логи и краш-логи удаляем
                            System.IO.File.Delete(file);
                            deletedFiles++;
                        }
                    }
                    catch { failedToDelete++; }
                }
            }

            IsFeedbackVisible = true;
            if (failedToDelete > 0)
            {
                FeedbackSeverity = Microsoft.UI.Xaml.Controls.InfoBarSeverity.Warning;
                FeedbackTitle = "Очистка завершена с предупреждениями";
                FeedbackMessage = $"Удалено/очищено файлов: {deletedFiles}. Не удалось: {failedToDelete} (возможно, используются).";
            }
            else
            {
                FeedbackSeverity = Microsoft.UI.Xaml.Controls.InfoBarSeverity.Success;
                FeedbackTitle = "Кэш и логи очищены";
                FeedbackMessage = $"Успешно удалено/очищено файлов: {deletedFiles}.";
            }
        }
        catch (System.Exception ex)
        {
            IsFeedbackVisible = true;
            FeedbackSeverity = Microsoft.UI.Xaml.Controls.InfoBarSeverity.Error;
            FeedbackTitle = "Ошибка при очистке";
            FeedbackMessage = ex.Message;
        }
    }
}
