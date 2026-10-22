using System;
using Leo.IncForge.App.Shell;

namespace Leo.IncForge.App.Navigation;

/// <summary>
/// Контракт управления навигацией и вкладками между окнами приложения.
/// Исключает сильную сцепку дочерних компонентов со статическим синглтоном MainPage.Current.
/// </summary>
public interface INavigationService
{
    /// <summary>
    /// Переходит к указанному инструменту по его уникальному тегу меню.
    /// </summary>
    /// <param name="menuTag">Тег инструмента, например <c>Converter</c>.</param>
    void NavigateToTool(string menuTag);

    /// <summary>
    /// Открывает инструмент в новом отдельном окне по его уникальному тегу.
    /// </summary>
    /// <param name="menuTag">Тег инструмента, например <c>Converter</c>.</param>
    void OpenToolInSeparateWindow(string menuTag);

    /// <summary>
    /// Возвращает вкладку из отдельного окна обратно в коллекцию вкладок главного окна.
    /// </summary>
    /// <param name="tabInfo">Метаданные возвращаемой вкладки.</param>
    void RestoreTab(TabInfo tabInfo);

    /// <summary>
    /// Закрывает указанную вкладку.
    /// </summary>
    /// <param name="tabInfo">Метаданные закрываемой вкладки.</param>
    void CloseTab(TabInfo tabInfo);

    /// <summary>
    /// Регистрирует активный хост навигации (главную страницу).
    /// </summary>
    void AttachHost(INavigationHost host);

    /// <summary>
    /// Отсоединяет активный хост навигации при выгрузке страницы.
    /// </summary>
    void DetachHost(INavigationHost host);
}

/// <summary>
/// Интерфейс главного контейнера навигации приложения.
/// </summary>
public interface INavigationHost
{
    /// <summary>
    /// Выполняет переход к инструменту по его определению.
    /// </summary>
    void NavigateTo(ToolDefinition tool);

    /// <summary>
    /// Открывает инструмент в отдельном окне.
    /// </summary>
    void OpenInSeparateWindow(ToolDefinition tool);

    /// <summary>
    /// Восстанавливает вкладку в коллекцию главного окна.
    /// </summary>
    void RestoreTab(TabInfo tabInfo);

    /// <summary>
    /// Закрывает вкладку.
    /// </summary>
    void CloseTab(TabInfo tabInfo);
}
