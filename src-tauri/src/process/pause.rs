//! Coordinates instant pause and resume of background operations and their child processes.

use crate::error::{MelcoraError, Result};
use crate::process::tree::ProcessTreeHandle;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

static NEXT_PROCESS_HANDLE_ID: AtomicU64 = AtomicU64::new(1);

tokio::task_local! {
    static TASK_PAUSE_CONTROLLER: Arc<PauseController>;
}

/// Runs an async task with a bound pause controller.
pub async fn with_pause_controller<F, T>(controller: Arc<PauseController>, future: F) -> T
where
    F: Future<Output = T>,
{
    TASK_PAUSE_CONTROLLER.scope(controller, future).await
}

/// Returns the pause controller of the current async task, if set.
#[must_use]
pub fn current_pause_controller() -> Option<Arc<PauseController>> {
    TASK_PAUSE_CONTROLLER.try_with(Arc::clone).ok()
}

/// Thread-safe pause controller for a batch operation and its live child process trees.
/// Uses a `tokio::sync::watch` channel to prevent lost wakeups across all OSes.
#[derive(Debug)]
pub struct PauseController {
    state_tx: watch::Sender<bool>,
    active_processes: Mutex<HashMap<u64, Weak<ProcessTreeHandle>>>,
}

impl Default for PauseController {
    fn default() -> Self {
        let (state_tx, _rx) = watch::channel(false);
        Self {
            state_tx,
            active_processes: Mutex::new(HashMap::new()),
        }
    }
}

impl PauseController {
    /// Creates a new pause controller in the active (unpaused) state.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Returns `true` if the operation is currently paused.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        *self.state_tx.borrow()
    }

    /// Returns a subscriber for pause state changes (without risk of lost wakeups).
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<bool> {
        self.state_tx.subscribe()
    }

    /// Pauses the operation and immediately suspends all running child processes.
    /// Returns `true` if the state transitioned from active to paused.
    pub fn pause(&self) -> bool {
        let transitioned = self.state_tx.send_if_modified(|paused| {
            if *paused {
                false
            } else {
                *paused = true;
                true
            }
        });
        if !transitioned {
            return false;
        }

        for handle in self.live_handles() {
            handle.suspend_tree();
        }
        true
    }

    /// Resumes the operation, unfreezes suspended processes, and unblocks the queue.
    /// Returns `true` if the operation was actually paused.
    pub fn resume(&self) -> bool {
        let transitioned = self.state_tx.send_if_modified(|paused| {
            if *paused {
                *paused = false;
                true
            } else {
                false
            }
        });
        if !transitioned {
            return false;
        }

        for handle in self.live_handles() {
            handle.resume_tree();
        }
        true
    }

    /// Registers a live process tree and immediately suspends it if pause is active.
    #[must_use]
    pub fn register(self: &Arc<Self>, handle: &Arc<ProcessTreeHandle>) -> PauseProcessGuard {
        let id = NEXT_PROCESS_HANDLE_ID.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.active_processes.lock() {
            guard.retain(|_, weak| weak.strong_count() > 0);
            guard.insert(id, Arc::downgrade(handle));
        }
        if self.is_paused() {
            handle.suspend_tree();
        }
        PauseProcessGuard {
            id,
            controller: Arc::clone(self),
        }
    }

    /// Suspends execution of the current task until resumed or cancelled.
    pub async fn wait_if_paused(&self, token: &CancellationToken) -> Result<()> {
        let mut rx = self.state_tx.subscribe();
        if !*rx.borrow_and_update() {
            return Ok(());
        }

        tokio::select! {
            biased;
            () = token.cancelled() => Err(MelcoraError::Cancelled),
            res = rx.wait_for(|paused| !*paused) => match res {
                Ok(_) => Ok(()),
                Err(_) => Ok(()),
            }
        }
    }

    fn live_handles(&self) -> Vec<Arc<ProcessTreeHandle>> {
        let Ok(mut guard) = self.active_processes.lock() else {
            return Vec::new();
        };
        let mut live = Vec::with_capacity(guard.len());
        guard.retain(|_, weak| {
            if let Some(strong) = weak.upgrade() {
                live.push(strong);
                true
            } else {
                false
            }
        });
        live
    }

    fn unregister(&self, id: u64) {
        if let Ok(mut guard) = self.active_processes.lock() {
            guard.remove(&id);
        }
    }
}

/// RAII registration guard for a live process in [`PauseController`].
#[derive(Debug)]
pub struct PauseProcessGuard {
    id: u64,
    controller: Arc<PauseController>,
}

impl Drop for PauseProcessGuard {
    fn drop(&mut self) {
        self.controller.unregister(self.id);
    }
}
