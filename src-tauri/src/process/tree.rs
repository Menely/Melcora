//! Cross-platform child process tree management:
//! Win32 Job Objects + `NtSuspendProcess`/`NtResumeProcess` on Windows
//! and process groups (`setpgid`/`killpg` + `SIGSTOP`/`SIGCONT`/`SIGKILL`) on Unix.

use tokio::process::Command;

/// Pre-configures child command options before spawning.
pub fn configure_command(command: &mut Command) {
    command.kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        // CREATE_NO_WINDOW (0x0800_0000) suppresses popup console windows.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(unix)]
    {
        // Place child in its own process group (pgid = pid)
        // so cancellation and pause can manage the entire tree via killpg.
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

    // SAFETY: standard ntdll.dll system calls to suspend/resume a process by HANDLE.
    #[allow(unsafe_code)]
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(process_handle: HANDLE) -> i32;
        fn NtResumeProcess(process_handle: HANDLE) -> i32;
    }

    /// Buffer for enumerating child PIDs inside a Job Object (aligned to the header).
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

    /// Shared process tree handle for thread-safe suspension and termination.
    #[derive(Debug)]
    pub struct ProcessTreeHandle {
        job_handle: Option<HANDLE>,
        root_pid: Option<u32>,
        is_suspended: AtomicBool,
    }

    // SAFETY: Win32 HANDLE for the Job Object is only used in thread-safe syscalls
    // and is closed exactly once when the last Arc<ProcessTreeHandle> is dropped.
    #[allow(unsafe_code)]
    unsafe impl Send for ProcessTreeHandle {}
    #[allow(unsafe_code)]
    unsafe impl Sync for ProcessTreeHandle {}

    impl ProcessTreeHandle {
        /// Suspends all processes in the tree (`NtSuspendProcess`).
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
                // SAFETY: only suspend/resume access rights are requested for an existing PID.
                if let Ok(proc_handle) = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, false, pid) }
                {
                    let status = unsafe { NtSuspendProcess(proc_handle) };
                    if status < 0 {
                        debug!(
                            pid,
                            status, "NtSuspendProcess returned an error while pausing process"
                        );
                    }
                    let _ = unsafe { CloseHandle(proc_handle) };
                }
            });
        }

        /// Resumes all suspended processes in the tree (`NtResumeProcess`).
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
                // SAFETY: only resume access rights are requested for an existing PID.
                if let Ok(proc_handle) = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, false, pid) }
                {
                    let status = unsafe { NtResumeProcess(proc_handle) };
                    if status < 0 {
                        debug!(
                            pid,
                            status, "NtResumeProcess returned an error while resuming process"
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
                // SAFETY: initialized aligned buffer passed with its exact byte size.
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
                // SAFETY: handle is closed exactly once when ProcessTreeHandle is dropped.
                let _ = unsafe { CloseHandle(job) };
            }
        }
    }

    /// Isolated Windows Job Object handle bound to a child process.
    #[derive(Debug)]
    pub struct ProcessTreeGuard {
        handle: Arc<ProcessTreeHandle>,
    }

    impl ProcessTreeGuard {
        /// Creates a Job Object with kill-on-close and assigns the child process to it.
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

            // SAFETY: creates an anonymous Job Object with a valid limits structure.
            let job = match unsafe { CreateJobObjectW(None, None) } {
                Ok(handle) => handle,
                Err(err) => {
                    warn!(error = %err, "Failed to create Windows Job Object");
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
                warn!(error = %err, "Failed to configure KILL_ON_JOB_CLOSE on Job Object");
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
                // If Melcora itself is already running inside a restricted Job without nesting rights,
                // log a debug message and fall back to direct root_pid termination.
                debug!(
                    error = %err,
                    "Failed to assign process to Job Object; falling back to direct termination"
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

        /// Returns a shared tree handle for registration with the pause controller.
        #[must_use]
        pub fn share_handle(&self) -> Arc<ProcessTreeHandle> {
            Arc::clone(&self.handle)
        }

        /// Forcefully terminates the entire Job Object and the child process itself.
        #[allow(unsafe_code)]
        pub async fn kill_tree(&mut self, child: &mut Child) {
            if let Some(job) = self.handle.job_handle {
                // SAFETY: job handle remains valid until the last Arc<ProcessTreeHandle> drops.
                if let Err(err) = unsafe { TerminateJobObject(job, 1) } {
                    debug!(error = %err, "TerminateJobObject failed while stopping process tree");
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

    /// Shared Unix process group handle for suspension and resumption.
    #[derive(Debug)]
    pub struct ProcessTreeHandle {
        pid: Option<i32>,
        is_suspended: AtomicBool,
    }

    impl ProcessTreeHandle {
        /// Suspends the entire process group via `SIGSTOP` (falling back to direct `kill`).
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

        /// Resumes the process group via `SIGCONT` (falling back to direct `kill`).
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
        // SAFETY: pid > 0 corresponds to the child's own process group (pgid == pid) created at spawn.
        let pg_rc = unsafe { libc::killpg(pid, signal) };
        if pg_rc != 0 {
            let err = std::io::Error::last_os_error();
            debug!(pid, signal = signal_name, error = %err, "killpg failed; trying direct kill");
            // SAFETY: fallback to signaling the specific child process if pgid is isolated (Flatpak/sandbox).
            let pid_rc = unsafe { libc::kill(pid, signal) };
            if pid_rc != 0 {
                let kill_err = std::io::Error::last_os_error();
                debug!(pid, signal = signal_name, error = %kill_err, "Direct kill also failed");
            }
        }
    }

    /// Unix process group guard (`pgid == pid`).
    #[derive(Debug)]
    pub struct ProcessTreeGuard {
        handle: Arc<ProcessTreeHandle>,
    }

    impl Drop for ProcessTreeGuard {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            if let Some(pid) = self.handle.pid.filter(|&pid| pid > 0) {
                // SAFETY: pgid belongs to the isolated child process group.
                // Direct kill is skipped because the root PID could have been reused after wait.
                let result = unsafe { libc::killpg(pid, libc::SIGKILL) };
                if result != 0 {
                    let error = std::io::Error::last_os_error();
                    if error.raw_os_error() != Some(libc::ESRCH) {
                        debug!(pid, error = %error, "Failed to terminate process group on guard drop");
                    }
                }
            }
        }
    }

    impl ProcessTreeGuard {
        /// Captures the child process group identifier.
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

        /// Returns a shared process group handle for the pause controller.
        #[must_use]
        pub fn share_handle(&self) -> Arc<ProcessTreeHandle> {
            Arc::clone(&self.handle)
        }

        /// Sends `SIGKILL` to the entire process group, then awaits `child` termination.
        #[allow(unsafe_code)]
        pub async fn kill_tree(&mut self, child: &mut Child) {
            send_signal_to_tree(self.handle.pid, libc::SIGKILL, "SIGKILL");
            let _ = child.kill().await;
        }
    }
}

pub use imp::{ProcessTreeGuard, ProcessTreeHandle};
