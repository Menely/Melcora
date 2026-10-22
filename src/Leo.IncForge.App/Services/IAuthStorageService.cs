using System.Collections.Generic;
using Leo.IncForge.Core.Models;

namespace Leo.IncForge.App.Services;

/// <summary>
/// Интерфейс для безопасного управления сохраненными шаблонами авторизации.
/// </summary>
public interface IAuthStorageService
{
    /// <summary>
    /// Коллекция сохраненных шаблонов.
    /// </summary>
    List<AuthPreset> AuthPresets { get; set; }

    /// <summary>
    /// Индекс последнего выбранного шаблона.
    /// </summary>
    int SelectedAuthPresetIndex { get; set; }

    /// <summary>
    /// Загружает шаблоны из хранилища и расшифровывает пароли.
    /// </summary>
    void Load();

    /// <summary>
    /// Сохраняет шаблоны в хранилище, предварительно зашифровав пароли.
    /// </summary>
    void Save();
}
