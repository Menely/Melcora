namespace Leo.IncForge.Core.Entities;

using System.Collections.Generic;

/// <summary>
/// Представляет единицу задания на извлечение потоков из медиафайла.
/// Иммутабельная доменная модель.
/// </summary>
/// <param name="Id">Уникальный идентификатор задания.</param>
/// <param name="InputFilePath">Абсолютный путь к исходному файлу.</param>
/// <param name="OutputDirectory">Абсолютный путь к папке назначения.</param>
/// <param name="ExtractVideo">Флаг извлечения видеопотоков.</param>
/// <param name="ExtractAudio">Флаг извлечения аудиодорожек.</param>
/// <param name="ExtractSubtitles">Флаг извлечения субтитров.</param>
/// <param name="ExtractFonts">Флаг извлечения шрифтов (вложений).</param>
/// <param name="PackToContainers">Флаг упаковки извлечённых потоков в контейнеры.</param>
/// <param name="CreateSubfolder">Создать отдельную подпапку для результатов этого файла.</param>
/// <param name="SelectedStreams">
/// Абсолютные индексы потоков в исходном файле, выбранные пользователем.
/// Если список пуст, извлекаются все потоки, соответствующие включённым флагам.
/// </param>
public sealed record ExtractionJob(
    Guid Id,
    string InputFilePath,
    string OutputDirectory,
    bool ExtractVideo,
    bool ExtractAudio,
    bool ExtractSubtitles,
    bool ExtractFonts,
    bool PackToContainers,
    bool CreateSubfolder,
    IReadOnlyList<int>? SelectedStreams = null)
{
    /// <summary>
    /// Создаёт новое задание на извлечение.
    /// </summary>
    public static ExtractionJob Create(
        string inputFilePath,
        string outputDirectory,
        bool extractVideo,
        bool extractAudio,
        bool extractSubtitles,
        bool extractFonts,
        bool packToContainers,
        bool createSubfolder,
        IReadOnlyList<int>? selectedStreams = null)
    {
        return new ExtractionJob(
            Id: Guid.NewGuid(),
            InputFilePath: inputFilePath,
            OutputDirectory: outputDirectory,
            ExtractVideo: extractVideo,
            ExtractAudio: extractAudio,
            ExtractSubtitles: extractSubtitles,
            ExtractFonts: extractFonts,
            PackToContainers: packToContainers,
            CreateSubfolder: createSubfolder,
            SelectedStreams: selectedStreams);
    }
}