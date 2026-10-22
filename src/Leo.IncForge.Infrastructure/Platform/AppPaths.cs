namespace Leo.IncForge.Infrastructure.Platform;

using System;
using System.IO;

using Microsoft.Extensions.Logging;

using Leo.IncForge.Core.Abstractions;

/// <summary>
/// Каталоги данных переносимой программы.
/// </summary>
/// <remarks>
/// Данные лежат рядом с исполняемым файлом: переносить программу целиком
/// не требуется, копия работает на другой машине без настройки.
/// Переключателя режима хранения нет намеренно.
/// </remarks>
public sealed class AppPaths : IAppPaths
{
    /// <summary>
    /// Имя файла, которым проверяется возможность записи в каталог программы.
    /// Удаляется сразу после проверки.
    /// </summary>
    private const string WriteProbeFileName = ".write-probe.tmp";

    /// <summary>
    /// Имя каталога временных файлов внутри каталога программы.
    /// </summary>
    private const string TempFolderName = "temp";

    private readonly ILogger<AppPaths> _logger;

    /// <inheritdoc />
    public string DataDirectory { get; } = AppContext.BaseDirectory;

    /// <inheritdoc />
    public string TempDirectory { get; } = Path.Combine(AppContext.BaseDirectory, TempFolderName);

    /// <summary>
    /// Инициализирует каталоги и проверяет их доступность для записи.
    /// </summary>
    /// <param name="logger">Журнал для сообщения о недоступном месте.</param>
    public AppPaths(ILogger<AppPaths> logger)
    {
        _logger = logger;

        EnsureWritable(DataDirectory, "данных программы");
        EnsureWritable(TempDirectory, "временных файлов");
    }

    private void EnsureWritable(string directory, string purpose)
    {
        try
        {
            Directory.CreateDirectory(directory);

            string probePath = Path.Combine(directory, WriteProbeFileName);

            using FileStream probe = File.Create(probePath, 1, FileOptions.DeleteOnClose);
            probe.WriteByte(0);
        }
        catch (Exception ex)
        {
            // Каталог закрыт на запись (например, Program Files). Молча уводить
            // данные в другое место нельзя: они перестали бы переноситься вместе
            // с программой, а пользователь об этом не узнал бы.
            _logger.LogError(
                ex,
                "Каталог {Purpose} недоступен для записи ({Directory}). Данные сохраняться не будут.",
                purpose,
                directory);
        }
    }
}