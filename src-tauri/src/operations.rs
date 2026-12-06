//! Operation ownership, cancellation, and pause control decoupled from Tauri commands.
use crate::process::PauseController;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub(crate) struct OperationControl {
    id: uuid::Uuid,
    token: CancellationToken,
    pause: Arc<PauseController>,
}

/// Operation lease that releases only its own controller on drop.
pub struct OperationLease {
    key: String,
    control: OperationControl,
    registry: Arc<Mutex<HashMap<String, OperationControl>>>,
}
impl OperationLease {
    /// Returns the operation cancellation token.
    pub fn token(&self) -> CancellationToken {
        self.control.token.clone()
    }
    /// Returns the operation pause controller.
    pub fn pause(&self) -> Arc<PauseController> {
        Arc::clone(&self.control.pause)
    }
}
impl Drop for OperationLease {
    fn drop(&mut self) {
        let mut registry = self.registry.lock().unwrap_or_else(|p| p.into_inner());
        if registry
            .get(&self.key)
            .is_some_and(|c| c.id == self.control.id)
        {
            registry.remove(&self.key);
        }
    }
}
/// Operation registry owning cancellation, pause, and temporary resource occupancy.
#[derive(Default)]
pub struct OperationRegistry {
    active_operations: Arc<Mutex<HashMap<String, OperationControl>>>,
}

impl OperationRegistry {
    /// Registers an operation with automatic release and cancels any predecessor with the same key.
    pub fn register_operation(&self, key: &str) -> OperationLease {
        let control = OperationControl {
            id: uuid::Uuid::new_v4(),
            token: CancellationToken::new(),
            pause: PauseController::new(),
        };
        let mut registry = self
            .active_operations
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(previous) = registry.insert(key.to_owned(), control.clone()) {
            previous.token.cancel();
        }
        OperationLease {
            key: key.to_owned(),
            control,
            registry: Arc::clone(&self.active_operations),
        }
    }
    /// Registers a command, rejecting it if the tool slot is busy or cleanup is active.
    pub fn try_register_operation(&self, key: &str) -> Result<OperationLease, String> {
        self.acquire_operation(key, false)
    }
    /// Exclusively reserves the temporary directory for cleanup.
    pub fn reserve_cleanup(&self) -> Result<OperationLease, String> {
        self.acquire_operation("__temp_cleanup__", true)
    }
    /// Exclusively reserves tools until package installation finishes.
    pub fn reserve_tool_install(
        &self,
        window_label: &str,
        operation_id: uuid::Uuid,
    ) -> Result<OperationLease, String> {
        self.acquire_operation(
            &format!("__tool_install__:{window_label}:{operation_id}"),
            true,
        )
    }
    fn acquire_operation(&self, key: &str, cleanup: bool) -> Result<OperationLease, String> {
        let mut registry = self
            .active_operations
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let slot = key.rsplit_once(':').map(|(slot, _)| slot);
        let parallel_probe = key.contains("::extractor-probe:") || key.contains("::mediainfo:");
        let slot_busy = !parallel_probe
            && slot.is_some_and(|slot| {
                registry.keys().any(|existing| {
                    existing
                        .rsplit_once(':')
                        .is_some_and(|(other, _)| other == slot)
                })
            });
        if slot_busy
            || (cleanup && !registry.is_empty())
            || registry.contains_key(key)
            || registry.contains_key("__temp_cleanup__")
            || registry
                .keys()
                .any(|key| key.starts_with("__tool_install__:"))
        {
            return Err(
                "Operation is already in progress or temporary resources are busy".to_owned(),
            );
        }
        let control = OperationControl {
            id: uuid::Uuid::new_v4(),
            token: CancellationToken::new(),
            pause: PauseController::new(),
        };
        registry.insert(key.to_owned(), control.clone());
        Ok(OperationLease {
            key: key.to_owned(),
            control,
            registry: Arc::clone(&self.active_operations),
        })
    }
    /// Pauses an active operation and suspends its child processes.
    #[must_use]
    pub fn pause_operation(&self, key: &str) -> bool {
        let pause = {
            let Ok(guard) = self.active_operations.lock() else {
                return false;
            };
            guard
                .get(key)
                .filter(|ctrl| !ctrl.token.is_cancelled())
                .map(|ctrl| Arc::clone(&ctrl.pause))
        };
        pause.is_some_and(|ctrl| ctrl.pause())
    }

    /// Resumes an active operation and its suspended child processes.
    #[must_use]
    pub fn resume_operation(&self, key: &str) -> bool {
        let pause = {
            let Ok(guard) = self.active_operations.lock() else {
                return false;
            };
            guard
                .get(key)
                .filter(|ctrl| !ctrl.token.is_cancelled())
                .map(|ctrl| Arc::clone(&ctrl.pause))
        };
        pause.is_some_and(|ctrl| ctrl.resume())
    }

    /// Cancels an active operation by key and returns `true` if it was active.
    #[must_use]
    pub fn cancel_operation(&self, key: &str) -> bool {
        let registry = self
            .active_operations
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let prefix = format!("{key}:");
        let mut cancelled = false;
        for (registered, control) in registry.iter() {
            if registered == key || registered.starts_with(&prefix) {
                control.token.cancel();
                cancelled = true;
            }
        }
        cancelled
    }

    /// Cancels operations owned by a closing window without releasing their resource leases.
    pub fn cancel_window_operations(&self, window_label: &str) {
        let prefix = format!("{window_label}::");
        let install_prefix = format!("__tool_install__:{window_label}:");
        let registry = self
            .active_operations
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        for (key, control) in registry.iter() {
            if key.starts_with(&prefix) || key.starts_with(&install_prefix) {
                control.token.cancel();
            }
        }
    }

    /// Cancels all active background operations (e.g., when closing the main window).
    pub fn cancel_all_operations(&self) {
        if let Ok(guard) = self.active_operations.lock() {
            for ctrl in guard.values() {
                ctrl.token.cancel();
            }
        }
    }
}
