using System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Extensions.DependencyInjection;

namespace Melcora.App.Features.Logs;

/// <summary>
/// Страница общих журналов приложения.
/// </summary>
public sealed partial class LogsPage : Page
{
    /// <summary>
    /// Модель представления страницы журналов.
    /// </summary>
    public LogsViewModel ViewModel { get; }

    /// <summary>
    /// Инициализирует экземпляр <see cref="LogsPage"/>.
    /// </summary>
    public LogsPage()
    {
        ViewModel = Microsoft.Extensions.DependencyInjection.ServiceProviderServiceExtensions
            .GetRequiredService<LogsViewModel>(App.Current.Services);

        InitializeComponent();
        LogListView.ItemsSource = ViewModel.LogMessages;

        // Скроллим в конец списка при открытии, если уже есть логи
        if (ViewModel.LogMessages.Count > 0)
        {
            ScrollToBottom();
        }

        // Автоскролл при добавлении новых логов
        ViewModel.LogMessages.CollectionChanged += LogMessages_CollectionChanged;

        // Модель представления подписана на событие журнала приложения:
        // без освобождения подписка накапливалась при каждом открытии вкладки.
        Unloaded += OnPageUnloaded;
    }

    private void OnPageUnloaded(object sender, Microsoft.UI.Xaml.RoutedEventArgs e)
    {
        ViewModel.LogMessages.CollectionChanged -= LogMessages_CollectionChanged;

        ViewModel.Dispose();

        Unloaded -= OnPageUnloaded;
    }

    private void LogMessages_CollectionChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
    {
        if (e.Action == System.Collections.Specialized.NotifyCollectionChangedAction.Add)
        {
            ScrollToBottom();
        }
    }

    private void ScrollToBottom()
    {
        DispatcherQueue.TryEnqueue(() =>
        {
            if (ViewModel.LogMessages.Count > 0)
            {
                LogListView.ScrollIntoView(ViewModel.LogMessages[^1]);
            }
        });
    }
}
