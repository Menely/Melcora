namespace Leo.IncForge.Core.Abstractions;

/// <summary>
/// Определяет контракт для кодировщика видео.
/// Каждая реализация отвечает за один или несколько форматов вывода (MKV, MP4, WebM и др.).
/// </summary>
public interface IVideoEncoder : IMediaEncoder
{
}
