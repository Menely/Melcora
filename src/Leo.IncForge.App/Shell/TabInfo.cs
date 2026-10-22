using System;

using CommunityToolkit.Mvvm.ComponentModel;

using Microsoft.UI.Xaml.Controls;

namespace Leo.IncForge.App.Shell;

/// <summary>
/// Содержит метаданные и состояние конкретной вкладки приложения.
/// Реализует <see cref="CommunityToolkit.Mvvm.ComponentModel.ObservableObject"/>
/// для корректной привязки данных к TabView.TabItemsSource.
/// Свойства объявлены с обычным сеттером, так как XAML-компилятор
/// генерирует TypeInfo-активатор, создающий объект через parameterless
/// конструктор, а затем устанавливает поля поочерёдно.
/// </summary>
public sealed class TabInfo : ObservableObject
{
    /// <summary>
    /// Тип страницы WinUI 3, отображаемой во вкладке.
    /// </summary>
    public Type PageType { get; set; } = typeof(Page);

    /// <summary>
    /// Текстовый заголовок вкладки.
    /// </summary>
    public string Header { get; set; } = string.Empty;

    /// <summary>
    /// Шестнадцатеричный код иконки (Glyph) шрифта Segoe MDL2 Assets.
    /// </summary>
    public string IconGlyph { get; set; } = "\xE8AB";

    /// <summary>
    /// Уникальный тег вкладки, соответствующий тегу элемента навигации.
    /// </summary>
    public string Tag { get; set; } = string.Empty;

    /// <summary>
    /// Признак возможности закрытия вкладки пользователем.
    /// Главная страница (<see cref="HomePage"/>) не закрывается.
    /// </summary>
    public bool IsClosable { get; set; } = true;

    /// <summary>
    /// Кэшированный экземпляр страницы для сохранения состояния ввода
    /// при переключении между вкладками.
    /// </summary>
    public Page? PageInstance { get; set; }
}
