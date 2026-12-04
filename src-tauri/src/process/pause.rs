//! Координация мгновенной приостановки и возобновления фоновых операций и их дочерних процессов.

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

/// Запускает асинхронную задачу с привязанным контроллером паузы.
pub async fn with_pause_controller<F, T>(controller: Arc<PauseController>, future: F) -> T
where
    F: Future<Output = T>,
{
    TASK_PAUSE_CONTROLLER.scope(controller, future).await
}

/// Возвращает контроллер паузы текущей асинхронной задачи, если он задан.
#[must_use]
pub fn current_pause_controller() -> Option<Arc<PauseController>> {
    TASK_PAUSE_CONTROLLER.try_with(Arc::clone).ok()
}

/// Потокобезопасный контроллер паузы пакетной операции и живых деревьев дочерних процессов.
/// Использует канал `tokio::sync::watch`, исключая пропущенные уведомления (lost wakeup) на всех ОС.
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
    /// Создаёт новый контроллер паузы в активном (не приостановленном) состоянии.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Возвращает `true`, если операция сейчас находится на паузе.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        *self.state_tx.borrow()
    }

    /// Возвращает подписчика изменений состояния паузы (без риска lost wakeup).
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<bool> {
        self.state_tx.subscribe()
    }

    /// Ставит операцию на паузу и немедленно приостанавливает все текущие дочерние процессы.
    /// Возвращает `true`, если состояние изменилось с активного на паузу.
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

    /// Снимает операцию с паузы, возобновляет замороженные процессы и разблокирует очередь.
    /// Возвращает `true`, если операция действительно находилась на паузе.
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

    /// Регистрирует живое дерево процессов и при активной паузе сразу приостанавливает его.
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

    /// Приостанавливает выполнение текущей задачи до снятия паузы или отмены.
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

/// RAII-регистратор живого процесса в [`PauseController`].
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
