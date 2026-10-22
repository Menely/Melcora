using System;
using Microsoft.Extensions.Logging;
using Leo.IncForge.App.Shell;

namespace Leo.IncForge.App.Navigation;

/// <summary>
/// Реализация сервиса навигации приложения.
/// Координирует запросы на переключение страниц и открытие инструментов между окнами.
/// </summary>
public sealed class NavigationService : INavigationService
{
    private readonly ILogger<NavigationService>? _logger;
    private INavigationHost? _host;

    public NavigationService(ILogger<NavigationService>? logger = null)
    {
        _logger = logger;
    }

    /// <inheritdoc/>
    public void AttachHost(INavigationHost host)
    {
        _host = host;
    }

    /// <inheritdoc/>
    public void DetachHost(INavigationHost host)
    {
        if (ReferenceEquals(_host, host))
        {
            _host = null;
        }
    }

    /// <inheritdoc/>
    public void NavigateToTool(string menuTag)
    {
        ToolDefinition? def = ToolRegistry.FindByTag(menuTag);
        if (def is null)
        {
            _logger?.LogWarning("Инструмент с тегом {Tag} не найден в реестре.", menuTag);
            return;
        }

        _host?.NavigateTo(def);
    }

    /// <inheritdoc/>
    public void OpenToolInSeparateWindow(string menuTag)
    {
        ToolDefinition? def = ToolRegistry.FindByTag(menuTag);
        if (def is null)
        {
            _logger?.LogWarning("Инструмент с тегом {Tag} не найден в реестре для выноса в окно.", menuTag);
            return;
        }

        _host?.OpenInSeparateWindow(def);
    }

    /// <inheritdoc/>
    public void RestoreTab(TabInfo tabInfo)
    {
        _host?.RestoreTab(tabInfo);
    }

    /// <inheritdoc/>
    public void CloseTab(TabInfo tabInfo)
    {
        _host?.CloseTab(tabInfo);
    }
}
