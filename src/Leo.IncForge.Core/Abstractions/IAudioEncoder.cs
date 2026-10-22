namespace Leo.IncForge.Core.Abstractions;

/// <summary>
/// Определяет контракт для кодировщика аудио.
/// Каждая реализация отвечает за один или несколько форматов вывода (QAAC, WAV, FLAC и др.).
/// </summary>
public interface IAudioEncoder : IMediaEncoder
{
}
