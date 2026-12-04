//! Индикатор прогресса на панели задач / в доке ОС.
//! На Windows использует COM-интерфейс `ITaskbarList3` в выделенном STA-потоке
//! с ограниченным каналом команд; на Unix предоставляет безопасную заглушку.

use serde::{Deserialize, Serialize};

/// Состояние системного индикатора прогресса ОС.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum TaskbarProgressState {
    /// Индикатор отключён.
    NoProgress = 0,
    /// Неопределённое состояние.
    Indeterminate = 0x1,
    /// Обычный ход выполнения.
    Normal = 0x2,
    /// Состояние ошибки.
    Error = 0x4,
    /// Состояние паузы.
    Paused = 0x8,
}

/// Контракт управления индикатором прогресса на панели задач ОС.
pub trait TaskbarProgress: Send + Sync {
    /// Устанавливает числовое значение прогресса.
    fn set_progress_value(&self, current: u64, total: u64);

    /// Устанавливает прогресс в процентах (`0.0..=100.0`).
    fn set_progress_percent(&self, percent: f64);

    /// Изменяет визуальное состояние индикатора.
    fn set_progress_state(&self, state: TaskbarProgressState);

    /// Сбрасывает индикатор прогресса.
    fn reset(&self);
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{TaskbarProgress, TaskbarProgressState};
    use std::sync::mpsc::{self, SyncSender};
    use std::thread::{self, JoinHandle};
    use tracing::{debug, warn};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        ITaskbarList3, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED,
        TBPFLAG, TaskbarList,
    };

    const TASKBAR_CHANNEL_CAPACITY: usize = 1024;

    enum TaskbarCommand {
        Attach(isize),
        SetValue(u64, u64),
        SetState(TaskbarProgressState),
    }

    /// Сервис управления прогрессом панели задач Windows через `ITaskbarList3`.
    #[derive(Debug)]
    pub struct SystemTaskbarProgress {
        sender: Option<SyncSender<TaskbarCommand>>,
        worker: Option<JoinHandle<()>>,
    }

    impl SystemTaskbarProgress {
        /// Создаёт сервис и запускает выделенный COM-поток панели задач.
        #[must_use]
        pub fn new() -> Self {
            let (sender, receiver) = mpsc::sync_channel::<TaskbarCommand>(TASKBAR_CHANNEL_CAPACITY);
            let worker = thread::Builder::new()
                .name("melcora-taskbar".to_owned())
                .spawn(move || run_com_worker(receiver))
                .ok();

            Self {
                sender: Some(sender),
                worker,
            }
        }

        /// Привязывает индикатор прогресса к дескриптору окна Windows (`HWND`).
        pub fn attach_window(&self, hwnd_raw: isize) {
            if let Some(sender) = &self.sender {
                let _ = sender.try_send(TaskbarCommand::Attach(hwnd_raw));
            }
        }
    }

    impl Default for SystemTaskbarProgress {
        fn default() -> Self {
            Self::new()
        }
    }

    impl TaskbarProgress for SystemTaskbarProgress {
        fn set_progress_value(&self, current: u64, total: u64) {
            if let Some(sender) = &self.sender {
                let _ = sender.try_send(TaskbarCommand::SetValue(current, total));
            }
        }

        fn set_progress_percent(&self, percent: f64) {
            let normalized = if percent.is_finite() {
                percent.clamp(0.0, 100.0).round() as u64
            } else {
                0
            };
            self.set_progress_value(normalized, 100);
        }

        fn set_progress_state(&self, state: TaskbarProgressState) {
            if let Some(sender) = &self.sender {
                let _ = sender.try_send(TaskbarCommand::SetState(state));
            }
        }

        fn reset(&self) {
            self.set_progress_state(TaskbarProgressState::NoProgress);
        }
    }

    impl Drop for SystemTaskbarProgress {
        fn drop(&mut self) {
            drop(self.sender.take());
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
        }
    }

    #[allow(unsafe_code)]
    fn run_com_worker(receiver: mpsc::Receiver<TaskbarCommand>) {
        let com_init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if com_init.is_err() {
            warn!(
                ?com_init,
                "Не удалось инициализировать COM для панели задач Windows"
            );
            return;
        }

        let taskbar: Option<ITaskbarList3> = create_taskbar_list();
        let mut hwnd_raw: isize = 0;
        let mut last_value: Option<(u64, u64)> = None;
        let mut last_state: Option<TaskbarProgressState> = None;

        while let Ok(command) = receiver.recv() {
            match command {
                TaskbarCommand::Attach(handle) => {
                    hwnd_raw = handle;
                    last_value = None;
                    last_state = None;
                }
                TaskbarCommand::SetValue(current, total) => {
                    if last_value == Some((current, total)) {
                        continue;
                    }
                    if hwnd_raw != 0
                        && let Some(ref tb) = taskbar
                    {
                        last_value = Some((current, total));
                        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
                        if let Err(err) = unsafe { tb.SetProgressValue(hwnd, current, total) } {
                            debug!(error = %err, "Ошибка вызова ITaskbarList3::SetProgressValue");
                        }
                    }
                }
                TaskbarCommand::SetState(state) => {
                    if last_state == Some(state) {
                        continue;
                    }
                    if state == TaskbarProgressState::NoProgress {
                        last_value = None;
                    }
                    if hwnd_raw != 0
                        && let Some(ref tb) = taskbar
                    {
                        last_state = Some(state);
                        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
                        let flags = map_state(state);
                        if let Err(err) = unsafe { tb.SetProgressState(hwnd, flags) } {
                            debug!(error = %err, "Ошибка вызова ITaskbarList3::SetProgressState");
                        }
                    }
                }
            }
        }

        drop(taskbar);
        unsafe { CoUninitialize() };
    }

    #[allow(unsafe_code)]
    fn create_taskbar_list() -> Option<ITaskbarList3> {
        let instance: ITaskbarList3 =
            match unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) } {
                Ok(tb) => tb,
                Err(err) => {
                    warn!(error = %err, "Не удалось создать COM-объект ITaskbarList3");
                    return None;
                }
            };

        if let Err(err) = unsafe { instance.HrInit() } {
            warn!(error = %err, "ITaskbarList3::HrInit завершился с ошибкой");
            return None;
        }

        Some(instance)
    }

    const fn map_state(state: TaskbarProgressState) -> TBPFLAG {
        match state {
            TaskbarProgressState::NoProgress => TBPF_NOPROGRESS,
            TaskbarProgressState::Indeterminate => TBPF_INDETERMINATE,
            TaskbarProgressState::Normal => TBPF_NORMAL,
            TaskbarProgressState::Error => TBPF_ERROR,
            TaskbarProgressState::Paused => TBPF_PAUSED,
        }
    }

    #[cfg(test)]
    mod regression_tests {
        use super::*;
        use std::time::Duration;

        #[test]
        fn full_queue_shutdown_closes_channel_before_join() -> Result<(), Box<dyn std::error::Error>>
        {
            let (sender, receiver) = mpsc::sync_channel(1);
            sender.send(TaskbarCommand::SetState(TaskbarProgressState::Normal))?;
            let (release, start) = mpsc::channel();
            let worker = thread::spawn(move || {
                let _ = start.recv();
                while receiver.recv().is_ok() {}
            });
            let service = SystemTaskbarProgress {
                sender: Some(sender),
                worker: Some(worker),
            };
            let (finished, done) = mpsc::channel();
            thread::spawn(move || {
                drop(service);
                let _ = finished.send(());
            });
            release.send(())?;
            assert!(done.recv_timeout(Duration::from_secs(2)).is_ok());
            Ok(())
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::{TaskbarProgress, TaskbarProgressState};
    use tracing::debug;

    /// Кроссплатформенная заглушка индикатора панели задач для Unix-систем.
    #[derive(Debug, Default)]
    pub struct SystemTaskbarProgress;

    impl SystemTaskbarProgress {
        /// Создаёт экземпляр сервиса индикации панели задач.
        #[must_use]
        pub const fn new() -> Self {
            Self
        }

        /// Регистрирует идентификатор окна (no-op на текущей ОС).
        pub fn attach_window(&self, _window_id: isize) {}
    }

    impl TaskbarProgress for SystemTaskbarProgress {
        fn set_progress_value(&self, _current: u64, _total: u64) {}

        fn set_progress_percent(&self, _percent: f64) {}

        fn set_progress_state(&self, state: TaskbarProgressState) {
            debug!(
                ?state,
                "Смена состояния прогресса панели задач (заглушка ОС)"
            );
        }

        fn reset(&self) {}
    }
}

pub use imp::SystemTaskbarProgress;
