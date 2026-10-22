namespace Leo.IncForge.App.Services;

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;

using Leo.IncForge.Core.Models;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализация сервиса управления авторизацией.
/// Пресеты авторизации хранятся в файле <c>auth_data.json</c> рядом с программой,
/// пароли защищены шифрованием с привязкой к текущему пользователю Windows.
/// </summary>
public sealed class AuthStorageService : IAuthStorageService
{
    /// <summary>
    /// Имя файла с данными авторизации.
    /// </summary>
    private const string FileName = "auth_data.json";

    /// <summary>
    /// Имя файла мастер-ключа шифрования.
    /// </summary>
    private const string MasterKeyFileName = "auth_data.key";

    /// <summary>
    /// Кодировка файла данных: UTF-8 без маркера порядка байтов.
    /// Маркер не нужен — файл читается программой, а не сторонними средствами.
    /// </summary>
    private static readonly UTF8Encoding Utf8WithoutBom = new(encoderShouldEmitUTF8Identifier: false);

    private readonly ILogger<AuthStorageService> _logger;
    private readonly object _gate = new();
    private readonly string _authFilePath;
    private readonly string _masterKeyPath;
    private AuthData _data = new();

    /// <summary>
    /// Пресеты, пароль которых не удалось расшифровать (например, файл перенесён
    /// с другого компьютера). Такие пресеты не сохраняются, чтобы не затереть
    /// исходные данные пустыми значениями.
    /// </summary>
    private readonly HashSet<string> _undecryptablePresetNames = new(StringComparer.Ordinal);

    /// <summary>
    /// Инициализирует экземпляр <see cref="AuthStorageService"/> и загружает данные.
    /// </summary>
    public AuthStorageService(ILogger<AuthStorageService> logger)
    {
        _logger = logger;
        _authFilePath = Path.Combine(AppContext.BaseDirectory, FileName);
        _masterKeyPath = Path.Combine(AppContext.BaseDirectory, MasterKeyFileName);

        Load();
    }

    /// <inheritdoc />
    public List<AuthPreset> AuthPresets
    {
        get
        {
            lock (_gate)
            {
                return _data.AuthPresets;
            }
        }
        set
        {
            lock (_gate)
            {
                _data.AuthPresets = value ?? new List<AuthPreset>();
            }
        }
    }

    /// <inheritdoc />
    public int SelectedAuthPresetIndex
    {
        get
        {
            lock (_gate)
            {
                return _data.SelectedAuthPresetIndex;
            }
        }
        set
        {
            lock (_gate)
            {
                _data.SelectedAuthPresetIndex = value;
            }
        }
    }

    /// <summary>
    /// Загружает пресеты из файла и расшифровывает пароли.
    /// </summary>
    public void Load()
    {
        try
        {
            if (!File.Exists(_authFilePath))
            {
                return;
            }

            string json = File.ReadAllText(_authFilePath, Utf8WithoutBom);
            AuthData? loadedData = JsonSerializer.Deserialize<AuthData>(json);

            if (loadedData is null)
            {
                return;
            }

            _undecryptablePresetNames.Clear();

            foreach (AuthPreset preset in loadedData.AuthPresets)
            {
                if (string.IsNullOrEmpty(preset.Password))
                {
                    continue;
                }

                if (EncryptionHelper.TryDecrypt(preset.Password, _masterKeyPath, out string password, out string error))
                {
                    preset.Password = password;
                }
                else
                {
                    // Значение не восстановлено: сохраняем его как есть и исключаем
                    // пресет из записи, чтобы не уничтожить данные безвозвратно.
                    _undecryptablePresetNames.Add(preset.Name);
                    _logger.LogWarning(
                        "Пароль пресета «{PresetName}» не расшифрован: {Reason}",
                        preset.Name,
                        error);
                }
            }

            lock (_gate)
            {
                _data = loadedData;
            }
        }
        catch (Exception ex)
        {
            _logger.LogError(ex, "Ошибка при загрузке файла {File}.", FileName);
        }
    }

    /// <summary>
    /// Сохраняет пресеты, шифруя пароли.
    /// </summary>
    public void Save()
    {
        try
        {
            AuthData snapshot;
            lock (_gate)
            {
                snapshot = new AuthData
                {
                    SelectedAuthPresetIndex = _data.SelectedAuthPresetIndex,
                    AuthPresets = _data.AuthPresets
                        .Where(preset => !_undecryptablePresetNames.Contains(preset.Name))
                        .Select(preset => new AuthPreset
                        {
                            Name = preset.Name,
                            Url = preset.Url,
                            Login = preset.Login,
                            Password = EncryptionHelper.Encrypt(preset.Password, _masterKeyPath)
                        })
                        .ToList()
                };
            }

            string json = JsonSerializer.Serialize(snapshot, new JsonSerializerOptions { WriteIndented = true });

            // Запись через временный файл: сбой или снятие питания в середине
            // записи не приводят к потере всего файла авторизации.
            string tempPath = _authFilePath + ".tmp";
            File.WriteAllText(tempPath, json, Utf8WithoutBom);
            File.Move(tempPath, _authFilePath, overwrite: true);
        }
        catch (Exception ex)
        {
            _logger.LogError(ex, "Ошибка при сохранении файла {File}.", FileName);
        }
    }

    /// <summary>
    /// Структура файла авторизации.
    /// </summary>
    private sealed class AuthData
    {
        public List<AuthPreset> AuthPresets { get; set; } = [];

        public int SelectedAuthPresetIndex { get; set; } = -1;
    }
}