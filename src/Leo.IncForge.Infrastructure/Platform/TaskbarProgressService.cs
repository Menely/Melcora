namespace Leo.IncForge.Infrastructure.Platform;

using System;
using System.Runtime.InteropServices;

using Leo.IncForge.Core.Abstractions;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализация сервиса управления прогрессом панели задач Windows
/// с использованием COM-интерфейса ITaskbarList3.
/// </summary>
/// <param name="logger">Журнал состояния индикатора.</param>
public sealed class TaskbarProgressService(ILogger<TaskbarProgressService> logger) : ITaskbarProgressService, IDisposable
{
    private readonly object _gate = new();

    private ITaskbarList3? _taskbarList;
    private nint _windowHandle;
    private bool _disposed;

    /// <summary>
    /// Признак того, что попытка инициализации COM уже выполнялась.
    /// </summary>
    private bool _initializationAttempted;

    /// <summary>
    /// Создаёт COM-объект панели задач и проверяет результат инициализации.
    /// Вызывается при первом обращении: первичный конструктор не позволяет
    /// выполнять инициализацию в теле класса.
    /// </summary>
    private void EnsureInitialized()
    {
        if (_taskbarList is not null || _initializationAttempted)
        {
            return;
        }

        _initializationAttempted = true;

        // COM-интерфейс панели задач существует только в Windows.
        // На других платформах индикация просто недоступна.
        if (!OperatingSystem.IsWindows())
        {
            return;
        }

        try
        {
            CTaskbarList taskbarObj = new();
            _taskbarList = (ITaskbarList3)taskbarObj;

            int hrInit = _taskbarList.HrInit();

            if (hrInit != 0)
            {
                logger.LogWarning(
                    "ITaskbarList3.HrInit вернул HRESULT {HrInit}. Индикация на панели задач недоступна.",
                    hrInit);

                ReleaseComObject(taskbarObj);
                _taskbarList = null;
            }
        }
        catch (Exception ex)
        {
            logger.LogWarning(ex, "Не удалось инициализировать COM-интерфейс ITaskbarList3.");
        }
    }

    /// <inheritdoc />
    public void AttachToWindow(nint windowHandle)
    {
        lock (_gate)
        {
            _windowHandle = windowHandle;
        }
    }

    /// <inheritdoc />
    public void SetProgressValue(ulong current, ulong total)
    {
        if (!TryGetTarget(out ITaskbarList3? taskbarList, out nint hwnd))
        {
            return;
        }

        int hr = taskbarList!.SetProgressValue(hwnd, current, total);
        LogFailure(hr, "SetProgressValue");
    }

    /// <inheritdoc />
    public void SetProgressPercent(double percent)
    {
        SetProgressValue((ulong)Math.Round(Math.Clamp(percent, 0.0, 100.0)), 100);
    }

    /// <inheritdoc />
    public void SetProgressState(TaskbarProgressState state)
    {
        if (!TryGetTarget(out ITaskbarList3? taskbarList, out nint hwnd))
        {
            return;
        }

        int hr = taskbarList!.SetProgressState(hwnd, (TBPFLAG)(int)state);
        LogFailure(hr, "SetProgressState");
    }

    /// <inheritdoc />
    public void Reset()
    {
        SetProgressState(TaskbarProgressState.NoProgress);
    }

    /// <inheritdoc />
    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed)
            {
                return;
            }

            _disposed = true;

            if (_taskbarList is not null)
            {
                // COM-объект освобождается явно: при неявном освобождении
                // счётчик ссылок живёт до конца процесса.
                ReleaseComObject(_taskbarList);
                _taskbarList = null;
            }
        }
    }

    /// <summary>
    /// Проверяет готовность сервиса к вызову и возвращает целевые объекты.
    /// </summary>
    private bool TryGetTarget(out ITaskbarList3? taskbarList, out nint hwnd)
    {
        lock (_gate)
        {
            EnsureInitialized();

            taskbarList = _disposed ? null : _taskbarList;
            hwnd = _windowHandle;
        }

        if (taskbarList is null || hwnd == nint.Zero)
        {
            return false;
        }

        return true;
    }

    /// <summary>
    /// Записывает в журнал ненулевой код возврата COM-вызова.
    /// </summary>
    private void LogFailure(int hr, string operation)
    {
        if (hr != 0)
        {
            logger.LogDebug("ITaskbarList3.{Operation} вернул HRESULT {HrResult}.", operation, hr);
        }
    }

    /// <summary>
    /// Освобождает COM-объект.
    /// </summary>
    private void ReleaseComObject(object comObject)
    {
        if (!OperatingSystem.IsWindows())
        {
            return;
        }

        try
        {
            if (Marshal.IsComObject(comObject))
            {
                Marshal.FinalReleaseComObject(comObject);
            }
        }
        catch (Exception ex)
        {
            logger.LogWarning(ex, "COM-объект панели задач не удалось освободить явно.");
        }
    }

    /// <summary>
    /// Флаги состояния индикатора панели задач.
    /// </summary>
    [Flags]
    private enum TBPFLAG
    {
        TBPF_NOPROGRESS = 0,
        TBPF_INDETERMINATE = 0x1,
        TBPF_NORMAL = 0x2,
        TBPF_ERROR = 0x4,
        TBPF_PAUSED = 0x8
    }

    /// <summary>
    /// Класс COM-панели задач.
    /// </summary>
    [ComImport]
    [Guid("56fdf344-fd6d-11d0-958a-006097c9a090")]
    [ClassInterface(ClassInterfaceType.None)]
    private class CTaskbarList { }

    /// <summary>
    /// Интерфейс ITaskbarList3.
    /// </summary>
    [ComImport]
    [Guid("ea1afb91-9e28-4b86-90e9-9e9f8a5eefaf")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ITaskbarList3
    {
        [PreserveSig] int HrInit();

        [PreserveSig] int AddTab(IntPtr hwnd);

        [PreserveSig] int DeleteTab(IntPtr hwnd);

        [PreserveSig] int ActivateTab(IntPtr hwnd);

        [PreserveSig] int SetActiveAlt(IntPtr hwnd);

        [PreserveSig] int MarkFullscreenWindow(IntPtr hwnd, [MarshalAs(UnmanagedType.Bool)] bool fFullscreen);

        [PreserveSig] int SetProgressValue(IntPtr hwnd, ulong ullCompleted, ulong ullTotal);

        [PreserveSig] int SetProgressState(IntPtr hwnd, TBPFLAG tbpFlags);
    }
}