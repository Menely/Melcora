//! Владение операциями, их отмена и пауза независимо от команд Tauri.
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

/// Регистрация операции: освобождает только собственный контроллер при завершении.
pub struct OperationLease {
    key: String,
    control: OperationControl,
    registry: Arc<Mutex<HashMap<String, OperationControl>>>,
}
impl OperationLease {
    /// Возвращает токен отмены операции.
    pub fn token(&self) -> CancellationToken {
        self.control.token.clone()
    }
    /// Возвращает контроллер паузы операции.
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
/// Реестр операций: владеет отменой, паузой и занятостью временных ресурсов.
#[derive(Default)]
pub struct OperationRegistry {
    active_operations: Arc<Mutex<HashMap<String, OperationControl>>>,
}

impl OperationRegistry {
    /// Регистрирует операцию с автоматическим освобождением и отменой предшественника.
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
    /// Регистрирует команду, отказывая при занятом инструменте или очистке ресурсов.
    pub fn try_register_operation(&self, key: &str) -> Result<OperationLease, String> {
        self.acquire_operation(key, false)
    }
    /// Исключительно резервирует каталог временных ресурсов для очистки.
    pub fn reserve_cleanup(&self) -> Result<OperationLease, String> {
        self.acquire_operation("__temp_cleanup__", true)
    }
    /// Исключительно резервирует инструменты до окончания установки.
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
        let parallel_probe = key.contains("::extractor-probe:") || key.starts_with("mediainfo:");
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
            return Err("Операция уже выполняется или временные ресурсы заняты".to_owned());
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
    /// Ставит активную операцию на паузу и замораживает её дочерние процессы.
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

    /// Снимает активную операцию с паузы и возобновляет её дочерние процессы.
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

    /// Отменяет активную операцию по ключу и возвращает `true`, если она была активна.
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

    /// Отменяет все активные фоновые операции (например, при закрытии главного окна).
    pub fn cancel_all_operations(&self) {
        if let Ok(guard) = self.active_operations.lock() {
            for ctrl in guard.values() {
                ctrl.token.cancel();
            }
        }
    }
}
