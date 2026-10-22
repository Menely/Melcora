using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

using Microsoft.Extensions.DependencyInjection;

namespace Leo.IncForge.App.Features.Home;

public sealed partial class HomePage : Page
{
    public HomeViewModel ViewModel { get; } =
        ServiceProviderServiceExtensions.GetRequiredService<HomeViewModel>(App.Current.Services);

    private readonly INavigationService _navigationService =
        ServiceProviderServiceExtensions.GetRequiredService<INavigationService>(App.Current.Services);

    public HomePage()
    {
        InitializeComponent();

        // Комментарий на русском языке: {Binding} без контекста данных даёт null
        // в свойствах, которые не умеют показывать пустое значение.
        DataContext = ViewModel;
    }



    /// <summary>
    /// Открывает выбранный инструмент в текущем окне.
    /// </summary>
    private void ToolCard_Click(object sender, RoutedEventArgs e)
    {
        if (GetTool(sender) is ToolCardItem tool)
        {
            _navigationService.NavigateToTool(tool.MenuTag);
        }
    }

    /// <summary>
    /// Открывает выбранный инструмент в отдельном окне.
    /// </summary>
    private void ToolCard_Separate_Click(object sender, RoutedEventArgs e)
    {
        // Пункт меню находится в отдельном всплывающем окне, поэтому
        // обход визуального дерева от него до карточки не доходит.
        // Инструмент берётся из DataContext, который в меню задан явно.
        ToolCardItem? tool = GetTool(sender)
            ?? (sender as FrameworkElement)?.DataContext as ToolCardItem;

        if (tool is not null)
        {
            _navigationService.OpenToolInSeparateWindow(tool.MenuTag);
        }
    }

    /// <summary>
    /// Извлекает описание инструмента из источника события.
    /// Тег задаётся в корне шаблона карточки, поэтому обработчики
    /// не зависят от конкретного инструмента.
    /// </summary>
    private static ToolCardItem? GetTool(object sender)
    {
        DependencyObject? current = sender as DependencyObject;

        while (current is not null)
        {
            if (current is FrameworkElement { Tag: ToolCardItem tool })
            {
                return tool;
            }

            current = VisualTreeHelper.GetParent(current);
        }

        return null;
    }
}