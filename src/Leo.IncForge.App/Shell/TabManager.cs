using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Microsoft.UI.Xaml.Controls;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// Менеджер управления вкладками приложения.
/// Отвечает за коллекцию открытых вкладок, кэширование экземпляров страниц
/// для сохранения состояния пользователя при закрытии и переключении,
/// а также синхронизацию активного представления.
/// </summary>
public sealed class TabManager
{
    private readonly Dictionary<Type, Page> _pageCache = new();

    /// <summary>
    /// Наблюдаемая коллекция активных вкладок для привязки к TabView.
    /// </summary>
    public ObservableCollection<TabInfo> Tabs { get; } = [];

    /// <summary>
    /// Текущая активная вкладка.
    /// </summary>
    public TabInfo? SelectedTab { get; private set; }

    /// <summary>
    /// Событие смены активной вкладки (передает старую и новую вкладку).
    /// </summary>
    public event Action<TabInfo?, TabInfo?>? ActiveTabChanged;

    /// <summary>
    /// Событие закрытия вкладки (передает закрытую вкладку).
    /// </summary>
    public event Action<TabInfo>? TabClosed;

    /// <summary>
    /// Получает или создает экземпляр страницы из кэша.
    /// </summary>
    public Page GetOrCreatePage(Type pageType)
    {
        if (_pageCache.TryGetValue(pageType, out Page? cachedPage))
        {
            return cachedPage;
        }

        // Попытка создания страницы через DI либо через активатор
        Page newPage;
        try
        {
            newPage = (Page)Microsoft.Extensions.DependencyInjection.ActivatorUtilities
                .CreateInstance(App.Current.Services, pageType);
        }
        catch
        {
            newPage = (Page)Activator.CreateInstance(pageType)!;
        }

        _pageCache[pageType] = newPage;
        return newPage;
    }

    /// <summary>
    /// Открывает вкладку инструмента или переключается на неё, если она уже открыта.
    /// Восстанавливает сохраненное состояние страницы из кэша.
    /// </summary>
    public TabInfo OpenTab(ToolDefinition tool)
    {
        // 1. Если вкладка уже открыта — просто активируем её
        foreach (TabInfo existing in Tabs)
        {
            if (existing.PageType == tool.PageType)
            {
                SetActiveTab(existing);
                return existing;
            }
        }

        // 2. Получаем страницу из кэша (сохраняет предыдущее состояние пользователя)
        Page page = GetOrCreatePage(tool.PageType);

        TabInfo newTab = new()
        {
            PageType = tool.PageType,
            Header = tool.Title,
            IconGlyph = tool.IconGlyph,
            Tag = tool.Tag,
            IsClosable = tool.IsClosable,
            PageInstance = page
        };

        Tabs.Add(newTab);
        SetActiveTab(newTab);
        return newTab;
    }

    /// <summary>
    /// Закрывает указанную вкладку.
    /// Состояние страницы в кэше сохраняется для мгновенного восстановления.
    /// </summary>
    public void CloseTab(TabInfo tabInfo)
    {
        if (!tabInfo.IsClosable)
        {
            return;
        }

        int index = Tabs.IndexOf(tabInfo);
        if (index < 0)
        {
            return;
        }

        bool wasSelected = ReferenceEquals(SelectedTab, tabInfo);
        Tabs.RemoveAt(index);
        TabClosed?.Invoke(tabInfo);

        if (wasSelected && Tabs.Count > 0)
        {
            int newIndex = Math.Clamp(index - 1, 0, Tabs.Count - 1);
            SetActiveTab(Tabs[newIndex]);
        }
        else if (Tabs.Count == 0)
        {
            SelectedTab = null;
            ActiveTabChanged?.Invoke(tabInfo, null);
        }
    }

    /// <summary>
    /// Возвращает вкладку из отдельного окна в основную панель.
    /// </summary>
    public void RestoreTab(TabInfo tabInfo)
    {
        // Проверяем, есть ли уже этот экземпляр или вкладка с тем же типом страницы
        foreach (TabInfo existing in Tabs)
        {
            if (ReferenceEquals(existing, tabInfo) || existing.PageType == tabInfo.PageType)
            {
                SetActiveTab(existing);
                return;
            }
        }

        // Гарантируем привязку сохраненного экземпляра страницы
        tabInfo.PageInstance ??= GetOrCreatePage(tabInfo.PageType);

        Tabs.Add(tabInfo);
        SetActiveTab(tabInfo);
    }

    /// <summary>
    /// Устанавливает активную вкладку и оповещает подписчиков.
    /// </summary>
    public void SetActiveTab(TabInfo? tabInfo)
    {
        if (ReferenceEquals(SelectedTab, tabInfo))
        {
            return;
        }

        TabInfo? oldTab = SelectedTab;
        SelectedTab = tabInfo;

        if (tabInfo is not null && tabInfo.PageInstance is null)
        {
            tabInfo.PageInstance = GetOrCreatePage(tabInfo.PageType);
        }

        ActiveTabChanged?.Invoke(oldTab, tabInfo);
    }
}
