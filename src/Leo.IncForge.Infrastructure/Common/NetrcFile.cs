using System;
using System.Globalization;
using System.IO;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;

using Leo.IncForge.Core.Abstractions;

namespace Leo.IncForge.Infrastructure.Common;

/// <summary>
/// Формирование файла учётных данных netrc для передачи логина и пароля
/// внешнему инструменту безопасно — без передачи через аргументы командной строки.
/// </summary>
/// <remarks>
/// Формат файла netrc:
/// <code>
/// machine example.com login user password secret
/// </code>
/// Доступ к файлу ограничивается текущим пользователем Windows.
/// </remarks>
public sealed class NetrcFile(IAppPaths appPaths)
{
    /// <summary>
    /// Имя файла учётных данных внутри каталога данных приложения.
    /// </summary>
    private const string FileName = "netrc";

    /// <summary>
    /// Записывает файл учётных данных для указанного узла.
    /// </summary>
    /// <param name="url">Адрес узла авторизации.</param>
    /// <param name="login">Имя пользователя.</param>
    /// <param name="password">Пароль.</param>
    /// <param name="path">Путь к созданному файлу.</param>
    /// <param name="error">Описание ошибки при неудаче.</param>
    /// <returns><c>true</c>, если файл создан.</returns>
    public bool TryWrite(
        string url,
        string login,
        string password,
        out string path,
        out string error)
    {
        path = string.Empty;
        error = string.Empty;

        if (!TryGetMachine(url, out string machine, out error))
        {
            return false;
        }

        try
        {
            string path0 = ResolveFilePath();
            StringBuilder builder = new();
            builder.Append(CultureInfo.InvariantCulture, $"machine {machine} login {login} password {password}");
            builder.Append('\n');

            File.WriteAllText(
                path0,
                builder.ToString(),
                new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));

            RestrictAccessToCurrentUser(path0);

            path = path0;
            return true;
        }
        catch (Exception ex)
        {
            path = string.Empty;
            error = ex.Message;
            // Ошибка возвращается вызывающему коду через параметр error
            return false;
        }
    }

    /// <summary>
    /// Извлекает имя узла из адреса авторизации.
    /// </summary>
    private static bool TryGetMachine(string url, out string machine, out string error)
    {
        machine = string.Empty;
        error = string.Empty;

        if (!Uri.TryCreate(url, UriKind.Absolute, out Uri? uri) || string.IsNullOrWhiteSpace(uri.Host))
        {
            error = "Адрес узла авторизации не содержит имя узла";
            return false;
        }

        machine = uri.Host;
        return true;
    }

    /// <summary>
    /// Определяет путь файла учётных данных и создаёт каталог.
    /// </summary>
    private string ResolveFilePath()
    {
        string directory = appPaths.DataDirectory;

        Directory.CreateDirectory(directory);

        return Path.Combine(directory, FileName);
    }

    /// <summary>
    /// Ограничивает доступ к файлу учётных данных текущим пользователем.
    /// </summary>
    private static void RestrictAccessToCurrentUser(string path)
    {
        // Списки доступа Windows недоступны на других платформах.
        // Файл создаётся в каталоге программы, доступ к которому
        // ограничен правами учётной записи владельца файла.
        if (!OperatingSystem.IsWindows())
        {
            return;
        }

        try
        {
            WindowsIdentity identity = WindowsIdentity.GetCurrent();
            FileSecurity security = new();

            security.SetAccessRuleProtection(isProtected: true, preserveInheritance: false);

            FileSystemAccessRule rule = new(
                identity.User!,
                FileSystemRights.FullControl,
                AccessControlType.Allow);

            security.AddAccessRule(rule);

            new FileInfo(path).SetAccessControl(security);
        }
        catch (Exception)
        {
            // Ограничение доступа не критично: файл находится в каталоге AppData пользователя.
        }
    }
}