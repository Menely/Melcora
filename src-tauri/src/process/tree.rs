//! Платформенное управление деревом дочерних процессов:
//! Win32 Job Object + `NtSuspendProcess`/`NtResumeProcess` на Windows
//! и группы процессов (`setpgid`/`killpg` + `SIGSTOP`/`SIGCONT`/`SIGKILL`) на Unix.

use tokio::process::Command;

/// Предварительно настраивает параметры дочерней команды перед запуском.
pub fn configure_command(command: &mut Command) {
    command.kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        // Флаг CREATE_NO_WINDOW (0x0800_0000) скрывает всплывающее консольное окно.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(unix)]
    {
        // Помещаем дочерний процесс в собственную группу процессов (pgid = pid),
        // чтобы при отмене и паузе управлять всем деревом через killpg.
        command.process_group(0);
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::process::Child;
    use tracing::{debug, warn};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation, QueryInformationJobObject,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME};

    // SAFETY: стандартные системные вызовы ntdll.dll для приостановки/возобновления процесса по HANDLE.
    #[allow(unsafe_code)]
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(process_handle: HANDLE) -> i32;
        fn NtResumeProcess(process_handle: HANDLE) -> i32;
    }

    /// Буфер для перечисления PID дочерних процессов внутри Job Object (выровнен по заголовку).
    #[repr(C)]
    struct JobProcessListBuffer {
        header: JOBOBJECT_BASIC_PROCESS_ID_LIST,
        extra_pids: [usize; 255],
    }

    impl Default for JobProcessListBuffer {
        fn default() -> Self {
            Self {
                header: JOBOBJECT_BASIC_PROCESS_ID_LIST::default(),
                extra_pids: [0; 255],
            }
        }
    }

    /// Разделяемый дескриптор дерева процессов для потокобезопасной приостановки и завершения.
    #[derive(Debug)]
    pub struct ProcessTreeHandle {
        job_handle: Option<HANDLE>,
        root_pid: Option<u32>,
        is_suspended: AtomicBool,
    }

    // SAFETY: Win32 HANDLE для Job Object используется только в потокобезопасных системных вызовах
    // и освобождается строго один раз при уничтожении последнего Arc<ProcessTreeHandle>.
    #[allow(unsafe_code)]
    unsafe impl Send for ProcessTreeHandle {}
    #[allow(unsafe_code)]
    unsafe impl Sync for ProcessTreeHandle {}

    impl ProcessTreeHandle {
        /// Приостанавливает все процессы дерева (`NtSuspendProcess`).
        #[allow(unsafe_code)]
        pub fn suspend_tree(&self) {
            if self
                .is_suspended
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
            self.for_each_pid(|pid| {
                // SAFETY: запрашиваются права только на приостановку/возобновление существующего PID.
                if let Ok(proc_handle) = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, false, pid) }
                {
                    let status = unsafe { NtSuspendProcess(proc_handle) };
                    if status < 0 {
                        debug!(
                            pid,
                            status, "NtSuspendProcess вернул ошибку при паузе процесса"
                        );
                    }
                    let _ = unsafe { CloseHandle(proc_handle) };
                }
            });
        }

        /// Возобновляет все приостановленные процессы дерева (`NtResumeProcess`).
        #[allow(unsafe_code)]
        pub fn resume_tree(&self) {
            if self
                .is_suspended
                .compare_exchange(true, false, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
            self.for_each_pid(|pid| {
                // SAFETY: запрашиваются права только на возобновление существующего PID.
                if let Ok(proc_handle) = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, false, pid) }
                {
                    let status = unsafe { NtResumeProcess(proc_handle) };
                    if status < 0 {
                        debug!(
                            pid,
                            status, "NtResumeProcess вернул ошибку при возобновлении процесса"
                        );
                    }
                    let _ = unsafe { CloseHandle(proc_handle) };
                }
            });
        }

        #[allow(unsafe_code)]
        fn for_each_pid(&self, mut action: impl FnMut(u32)) {
            if let Some(job) = self.job_handle {
                let mut buffer = JobProcessListBuffer::default();
                let mut returned_len = 0_u32;
                let buf_size = u32::try_from(size_of::<JobProcessListBuffer>()).unwrap_or(0);
                // SAFETY: передан инициализированный выровненный буфер с точным размером в байтах.
                let query_ok = unsafe {
                    QueryInformationJobObject(
                        Some(job),
                        JobObjectBasicProcessIdList,
                        std::ptr::addr_of_mut!(buffer).cast::<c_void>(),
                        buf_size,
                        Some(&mut returned_len),
                    )
                };
                if query_ok.is_ok() && buffer.header.NumberOfProcessIdsInList > 0 {
                    let count =
                        usize::try_from(buffer.header.NumberOfProcessIdsInList).unwrap_or(0);
                    let max_slots = 1 + buffer.extra_pids.len();
                    let safe_count = count.min(max_slots);
                    if let Ok(first_pid) = u32::try_from(buffer.header.ProcessIdList[0]) {
                        action(first_pid);
                    }
                    for &raw_pid in buffer.extra_pids.iter().take(safe_count.saturating_sub(1)) {
                        if let Ok(pid) = u32::try_from(raw_pid) {
                            action(pid);
                        }
                    }
                    return;
                }
            }

            if let Some(pid) = self.root_pid {
                action(pid);
            }
        }
    }

    impl Drop for ProcessTreeHandle {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            if let Some(job) = self.job_handle.take() {
                // SAFETY: дескриптор закрывается строго один раз при уничтожении ProcessTreeHandle.
                let _ = unsafe { CloseHandle(job) };
            }
        }
    }

    /// Изолированный дескриптор Job Object Windows, привязанный к дочернему процессу.
    #[derive(Debug)]
    pub struct ProcessTreeGuard {
        handle: Arc<ProcessTreeHandle>,
    }

    impl ProcessTreeGuard {
        /// Создаёт Job Object с автозавершением при закрытии и привязывает к нему процесс.
        #[allow(unsafe_code)]
        pub fn attach(child: &Child) -> Self {
            let root_pid = child.id();
            let Some(raw_proc_handle) = child.raw_handle() else {
                return Self {
                    handle: Arc::new(ProcessTreeHandle {
                        job_handle: None,
                        root_pid,
                        is_suspended: AtomicBool::new(false),
                    }),
                };
            };

            // SAFETY: создаётся анонимный Job Object с корректной структурой лимитов.
            let job = match unsafe { CreateJobObjectW(None, None) } {
                Ok(handle) => handle,
                Err(err) => {
                    warn!(error = %err, "Не удалось создать Job Object Windows");
                    return Self {
                        handle: Arc::new(ProcessTreeHandle {
                            job_handle: None,
                            root_pid,
                            is_suspended: AtomicBool::new(false),
                        }),
                    };
                }
            };

            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

            let set_res = unsafe {
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    std::ptr::addr_of!(info).cast::<c_void>(),
                    u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).unwrap_or(0),
                )
            };

            if let Err(err) = set_res {
                warn!(error = %err, "Не удалось настроить KILL_ON_JOB_CLOSE для Job Object");
                unsafe {
                    let _ = CloseHandle(job);
                }
                return Self {
                    handle: Arc::new(ProcessTreeHandle {
                        job_handle: None,
                        root_pid,
                        is_suspended: AtomicBool::new(false),
                    }),
                };
            }

            let proc_handle = HANDLE(raw_proc_handle);
            if let Err(err) = unsafe { AssignProcessToJobObject(job, proc_handle) } {
                // Если Melcora уже запущена внутри ограниченного Job без права вложенности,
                // логируем предупреждение и откатываемся на прямое управление по root_pid.
                debug!(
                    error = %err,
                    "Не удалось привязать процесс к Job Object; будет использовано прямое завершение"
                );
                unsafe {
                    let _ = CloseHandle(job);
                }
                return Self {
                    handle: Arc::new(ProcessTreeHandle {
                        job_handle: None,
                        root_pid,
                        is_suspended: AtomicBool::new(false),
                    }),
                };
            }

            Self {
                handle: Arc::new(ProcessTreeHandle {
                    job_handle: Some(job),
                    root_pid,
                    is_suspended: AtomicBool::new(false),
                }),
            }
        }

        /// Возвращает разделяемый дескриптор дерева для регистрации в контроллере паузы.
        #[must_use]
        pub fn share_handle(&self) -> Arc<ProcessTreeHandle> {
            Arc::clone(&self.handle)
        }

        /// Принудительно завершает весь Job Object и сам дочерний процесс.
        #[allow(unsafe_code)]
        pub async fn kill_tree(&mut self, child: &mut Child) {
            if let Some(job) = self.handle.job_handle {
                // SAFETY: дескриптор job валиден до Drop последнего Arc<ProcessTreeHandle>.
                if let Err(err) = unsafe { TerminateJobObject(job, 1) } {
                    debug!(error = %err, "TerminateJobObject вернул ошибку при остановке дерева");
                }
            }
            let _ = child.kill().await;
        }
    }
}

#[cfg(unix)]
mod imp {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::process::Child;
    use tracing::debug;

    /// Разделяемый дескриптор группы процессов Unix для приостановки и возобновления.
    #[derive(Debug)]
    pub struct ProcessTreeHandle {
        pid: Option<i32>,
        is_suspended: AtomicBool,
    }

    impl ProcessTreeHandle {
        /// Приостанавливает всю группу процессов сигналом `SIGSTOP` (с откатом на прямой `kill`).
        #[allow(unsafe_code)]
        pub fn suspend_tree(&self) {
            if self
                .is_suspended
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
            send_signal_to_tree(self.pid, libc::SIGSTOP, "SIGSTOP");
        }

        /// Возобновляет группу процессов сигналом `SIGCONT` (с откатом на прямой `kill`).
        #[allow(unsafe_code)]
        pub fn resume_tree(&self) {
            if self
                .is_suspended
                .compare_exchange(true, false, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
            send_signal_to_tree(self.pid, libc::SIGCONT, "SIGCONT");
        }
    }

    #[allow(unsafe_code)]
    fn send_signal_to_tree(pid: Option<i32>, signal: i32, signal_name: &str) {
        let Some(pid) = pid.filter(|&id| id > 0) else {
            return;
        };
        // SAFETY: pid > 0 соответствует собственной группе процессов (pgid == pid), созданной при spawn.
        let pg_rc = unsafe { libc::killpg(pid, signal) };
        if pg_rc != 0 {
            let err = std::io::Error::last_os_error();
            debug!(pid, signal = signal_name, error = %err, "killpg вернул ошибку; пробуем прямой kill");
            // SAFETY: откат на прямой сигнал конкретному дочернему процессу, если pgid изолирован средой (Flatpak/sandbox).
            let pid_rc = unsafe { libc::kill(pid, signal) };
            if pid_rc != 0 {
                let kill_err = std::io::Error::last_os_error();
                debug!(pid, signal = signal_name, error = %kill_err, "Прямой kill также не сработал");
            }
        }
    }

    /// Страж группы процессов Unix (`pgid == pid`).
    #[derive(Debug)]
    pub struct ProcessTreeGuard {
        handle: Arc<ProcessTreeHandle>,
    }

    impl Drop for ProcessTreeGuard {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            if let Some(pid) = self.handle.pid.filter(|&pid| pid > 0) {
                // SAFETY: pgid принадлежит изолированной группе дочернего процесса.
                // Прямой kill не вызывается: корневой PID после wait мог быть переиспользован.
                let result = unsafe { libc::killpg(pid, libc::SIGKILL) };
                if result != 0 {
                    let error = std::io::Error::last_os_error();
                    if error.raw_os_error() != Some(libc::ESRCH) {
                        debug!(pid, error = %error, "Не удалось завершить группу процессов при освобождении стража");
                    }
                }
            }
        }
    }

    impl ProcessTreeGuard {
        /// Фиксирует идентификатор группы процессов дочернего процесса.
        #[must_use]
        pub fn attach(child: &Child) -> Self {
            let pid = child
                .id()
                .and_then(|id| i32::try_from(id).ok())
                .filter(|&id| id > 0);
            Self {
                handle: Arc::new(ProcessTreeHandle {
                    pid,
                    is_suspended: AtomicBool::new(false),
                }),
            }
        }

        /// Возвращает разделяемый дескриптор группы процессов для контроллера паузы.
        #[must_use]
        pub fn share_handle(&self) -> Arc<ProcessTreeHandle> {
            Arc::clone(&self.handle)
        }

        /// Посылает `SIGKILL` всей группе процессов, затем ожидает завершения `child`.
        #[allow(unsafe_code)]
        pub async fn kill_tree(&mut self, child: &mut Child) {
            send_signal_to_tree(self.handle.pid, libc::SIGKILL, "SIGKILL");
            let _ = child.kill().await;
        }
    }
}

pub use imp::{ProcessTreeGuard, ProcessTreeHandle};
