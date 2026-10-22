namespace Leo.IncForge.Core.Entities;

/// <summary>
/// Представляет единицу задания на конвертацию одного файла.
/// Иммутабельная доменная модель.
/// </summary>
/// <param name="Id">Уникальный идентификатор задания.</param>
/// <param name="InputFilePath">Абсолютный путь к исходному файлу.</param>
/// <param name="OutputDirectory">Абсолютный путь к папке назначения.</param>
/// <param name="TargetFormat">Целевой формат кодека (например, "QAAC", "FLAC").</param>
/// <param name="EncoderSettings">Параметры кодирования в виде словаря ключ-значение.</param>
public sealed record ConversionJob(
    Guid Id,
    string InputFilePath,
    string OutputDirectory,
    string TargetFormat,
    IReadOnlyDictionary<string, string> EncoderSettings)
{
    /// <summary>
    /// Создаёт новое задание с автоматически сгенерированным идентификатором.
    /// </summary>
    public static ConversionJob Create(
        string inputFilePath,
        string outputDirectory,
        string targetFormat,
        IReadOnlyDictionary<string, string>? encoderSettings = null)
    {
        return new ConversionJob(
            Id: Guid.NewGuid(),
            InputFilePath: inputFilePath,
            OutputDirectory: outputDirectory,
            TargetFormat: targetFormat,
            EncoderSettings: encoderSettings ?? new Dictionary<string, string>());
    }
}
