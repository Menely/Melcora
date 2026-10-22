using System;

namespace Leo.IncForge.Core.Abstractions;

/// <summary>
/// Состояния индикатора прогресса на панели задач Windows.
/// </summary>
public enum TaskbarProgressState
{
    /// <summary>
    /// Индикатор отключен.
    /// </summary>
    NoProgress = 0,

    /// <summary>
    /// Неопределённое состояние (анимация бегущей строки).
    /// </summary>
    Indeterminate = 0x1,

    /// <summary>
    /// Обычный прогресс (зелёный цвет).
    /// </summary>
    Normal = 0x2,

    /// <summary>
    /// Ошибка (красный цвет).
    /// </summary>
    Error = 0x4,

    /// <summary>
    /// Пауза (жёлтый цвет).
    /// </summary>
    Paused = 0x8
}

/// <summary>
/// Определяет контракт для управления индикатором прогресса приложения
/// на панели задач Windows (Taskbar Item Progress).
/// </summary>
public interface ITaskbarProgressService
{
    /// <summary>
    /// Привязывает сервис к дескриптору окна приложения.
    /// </summary>
    /// <param name="windowHandle">Дескриптор главного окна (HWND).</param>
    void AttachToWindow(nint windowHandle);

    /// <summary>
    /// Устанавливает числовые значения прогресса (текущее и максимальное).
    /// </summary>
    /// <param name="current">Текущее значение (например, обработанные байты или проценты).</param>
    /// <param name="total">Максимальное значение.</param>
    void SetProgressValue(ulong current, ulong total);

    /// <summary>
    /// Устанавливает процент прогресса от 0.0 до 100.0.
    /// </summary>
    /// <param name="percent">Значение процента выполнения.</param>
    void SetProgressPercent(double percent);

    /// <summary>
    /// Устанавливает визуальное состояние индикатора прогресса.
    /// </summary>
    /// <param name="state">Состояние индикатора.</param>
    void SetProgressState(TaskbarProgressState state);

    /// <summary>
    /// Сбрасывает индикатор прогресса в исходное состояние.
    /// </summary>
    void Reset();
}
