using System;

namespace Leo.IncForge.Core.Models;

/// <summary>
/// Модель данных, представляющая собой сохраненный шаблон (пресет) для авторизации на сайтах.
/// Хранит данные для доступа к закрытым материалам (например, Boosty, Patreon).
/// </summary>
public class AuthPreset
{
    /// <summary>
    /// Пользовательское название шаблона (например, "Мой Boosty").
    /// </summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>
    /// Ссылка на сайт, к которому применяется данный шаблон (например, "https://boosty.to").
    /// </summary>
    public string Url { get; set; } = string.Empty;

    /// <summary>
    /// Логин или адрес электронной почты для входа.
    /// </summary>
    public string Login { get; set; } = string.Empty;

    /// <summary>
    /// Пароль для входа.
    /// </summary>
    public string Password { get; set; } = string.Empty;
}
