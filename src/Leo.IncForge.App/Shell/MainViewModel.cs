namespace Leo.IncForge.App.Shell;

/// <summary>
/// ViewModel главной страницы навигации.
/// Управляет состоянием активного раздела меню
/// и предоставляет команды для программной навигации.
/// </summary>
public partial class MainViewModel : ViewModelBase
{
    /// <summary>
    /// Тег текущего выбранного раздела навигации.
    /// Используется для синхронизации сайдбара
    /// с отображаемой во фрейме страницей.
    /// </summary>
    [ObservableProperty]
    private string _selectedTag = "Home";
}
