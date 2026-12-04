//! Состояние приложения `Melcora` в Tauri: композиция сервисов,
//! реестр активных операций с токенами отмены и кольцевой буфер журнала.

use crate::auth::AuthStore;
use crate::downloader::{MediaDownloader, YtdlpDownloader};
use crate::encoders::{ImageMagickEncoder, LibreOfficeEncoder, MediaEncoder, QaacEncoder};
use crate::extractor::StreamExtractor;
use crate::ffmpeg::{
    FfmpegAudioEncoder, FfmpegStreamExtractor, FfmpegVideoEncoder, FfprobeMediaProbe,
};
use crate::logging::{FileLogService, LogEntry, install_crash_hook};
use crate::media_info::MediaProbe;
use crate::portable::{AppPaths, PortablePaths};
use crate::process::{PauseController, ProcessRunner, SystemProcessRunner};
use crate::settings::SettingsStore;
use crate::statistics::StatisticsStore;
use crate::tools::{PortableToolLocator, SystemTaskbarProgress, ToolLocator};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use tracing::warn;

/// Контроллер активной операции с токеном отмены и управлением паузой.
#[derive(Clone)]
struct OperationControl {
    token: CancellationToken,
    pause: Arc<PauseController>,
}

const MAX_LOG_HISTORY: usize = 1000;

/// Общее потокобезопасное состояние настольного приложения `Melcora`.
pub struct AppState {
    /// Переносимые каталоги данных, временных файлов и логов.
    pub paths: Arc<PortablePaths>,
    /// Полиморфная ссылка на [`AppPaths`].
    pub app_paths: Arc<dyn AppPaths>,
    /// Хранилище пользовательских настроек.
    pub settings: Arc<SettingsStore>,
    /// Счётчики статистики и длительности работы.
    pub statistics: Arc<StatisticsStore>,
    /// Хранилище пресетов авторизации.
    pub auth_store: Arc<AuthStore>,
    /// Сервис записи логов в файл с ротацией.
    pub log_service: Arc<FileLogService>,
    /// Локатор портативных бинарников в `tools/`.
    pub tool_locator: Arc<PortableToolLocator>,
    /// Исполнитель внешних CLI-процессов с контролем дерева.
    pub process_runner: Arc<SystemProcessRunner>,
    /// Индикатор прогресса в панели задач ОС.
    pub taskbar: Arc<SystemTaskbarProgress>,
    /// Сервис анализа медиафайлов через `ffprobe`.
    pub media_probe: Arc<dyn MediaProbe>,
    /// Сервис извлечения отдельных потоков контейнеров.
    pub stream_extractor: Arc<dyn StreamExtractor>,
    /// Сервис анализа и загрузки через `yt-dlp`.
    pub downloader: Arc<dyn MediaDownloader>,
    /// Все доступные кодировщики медиа и документов.
    pub encoders: Vec<Arc<dyn MediaEncoder>>,
    /// Буфер последних записей лога для UI (до 1000 строк).
    pub log_history: Arc<Mutex<VecDeque<LogEntry>>>,
    /// Активные контроллеры фоновых операций по ключу (`"converter"`, `"extractor"`, `"downloader"`).
    active_operations: Mutex<HashMap<String, OperationControl>>,
    /// Время запуска приложения для расчёта длительности сессии.
    pub started_at: Instant,
}

impl AppState {
    /// Инициализирует все сервисы, каталоги и кодировщики приложения.
    #[must_use]
    pub fn initialize() -> Self {
        let paths = Arc::new(PortablePaths::from_executable().unwrap_or_else(|_| {
            PortablePaths::from_base_dir(std::env::temp_dir().join("Melcora"))
        }));
        let app_paths: Arc<dyn AppPaths> = paths.clone();

        let log_service = Arc::new(FileLogService::new(paths.logs_directory()));
        install_crash_hook(paths.logs_directory());

        let settings = Arc::new(SettingsStore::load(&app_paths));
        let statistics = Arc::new(StatisticsStore::load(&app_paths));
        let auth_store = Arc::new(AuthStore::load(&app_paths));

        let locator = Arc::new(
            PortableToolLocator::from_executable()
                .unwrap_or_else(|_| PortableToolLocator::from_base_dir(paths.data_directory())),
        );
        let tool_trait: Arc<dyn ToolLocator> = locator.clone();

        let process_runner = Arc::new(SystemProcessRunner::new());
        let runner_trait: Arc<dyn ProcessRunner> = process_runner.clone();

        let taskbar = Arc::new(SystemTaskbarProgress::new());

        let media_probe: Arc<dyn MediaProbe> = Arc::new(FfprobeMediaProbe::new(
            tool_trait.clone(),
            runner_trait.clone(),
        ));
        let stream_extractor: Arc<dyn StreamExtractor> = Arc::new(FfmpegStreamExtractor::new(
            tool_trait.clone(),
            runner_trait.clone(),
        ));
        let downloader: Arc<dyn MediaDownloader> = Arc::new(YtdlpDownloader::new(
            tool_trait.clone(),
            runner_trait.clone(),
            app_paths.clone(),
        ));

        let encoders: Vec<Arc<dyn MediaEncoder>> = vec![
            Arc::new(FfmpegAudioEncoder::new(
                tool_trait.clone(),
                runner_trait.clone(),
            )),
            Arc::new(FfmpegVideoEncoder::new(
                tool_trait.clone(),
                runner_trait.clone(),
            )),
            Arc::new(QaacEncoder::new(tool_trait.clone(), runner_trait.clone())),
            Arc::new(ImageMagickEncoder::new(
                tool_trait.clone(),
                runner_trait.clone(),
            )),
            Arc::new(LibreOfficeEncoder::new(
                tool_trait,
                runner_trait,
                app_paths.clone(),
            )),
        ];

        Self {
            paths,
            app_paths,
            settings,
            statistics,
            auth_store,
            log_service,
            tool_locator: locator,
            process_runner,
            taskbar,
            media_probe,
            stream_extractor,
            downloader,
            encoders,
            log_history: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_HISTORY))),
            active_operations: Mutex::new(HashMap::new()),
            started_at: Instant::now(),
        }
    }

    /// Подключает трансляцию новых записей журнала в буфер и во все окна UI.
    pub fn bind_log_forwarding(&self, app_handle: AppHandle) {
        let history = Arc::clone(&self.log_history);
        self.log_service
            .subscribe(Arc::new(move |entry: &LogEntry| {
                if let Ok(mut guard) = history.lock() {
                    if guard.len() >= MAX_LOG_HISTORY {
                        guard.pop_front();
                    }
                    guard.push_back(entry.clone());
                }
                if let Err(err) = app_handle.emit("melcora://log-entry", entry) {
                    warn!("Не удалось отправить запись лога в интерфейс: {err}");
                }
            }));
    }

    /// Регистрирует новый токен отмены и контроллер паузы для операции,
    /// предварительно отменяя предыдущую операцию с тем же ключом.
    #[must_use]
    pub fn begin_operation_with_pause(
        &self,
        key: &str,
    ) -> (CancellationToken, Arc<PauseController>) {
        let control = OperationControl {
            token: CancellationToken::new(),
            pause: PauseController::new(),
        };
        if let Ok(mut guard) = self.active_operations.lock()
            && let Some(prev) = guard.insert(key.to_string(), control.clone())
        {
            prev.token.cancel();
        }
        (control.token, control.pause)
    }

    /// Регистрирует новый токен отмены для операции, предварительно отменяя предыдущую с тем же ключом.
    #[must_use]
    pub fn begin_operation(&self, key: &str) -> CancellationToken {
        self.begin_operation_with_pause(key).0
    }

    /// Возвращает активный (не отменённый) токен для пакетной группы операций
    /// или регистрирует новый, если группа ещё не запущена.
    #[must_use]
    pub fn begin_or_reuse_operation(&self, key: &str) -> CancellationToken {
        if let Ok(mut guard) = self.active_operations.lock() {
            if let Some(existing) = guard.get(key)
                && !existing.token.is_cancelled()
            {
                return existing.token.clone();
            }
            let control = OperationControl {
                token: CancellationToken::new(),
                pause: PauseController::new(),
            };
            guard.insert(key.to_string(), control.clone());
            return control.token;
        }
        CancellationToken::new()
    }

    /// Удаляет контроллер операции после её завершения.
    pub fn finish_operation(&self, key: &str) {
        if let Ok(mut guard) = self.active_operations.lock() {
            guard.remove(key);
        }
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
        if let Ok(mut guard) = self.active_operations.lock()
            && let Some(ctrl) = guard.remove(key)
        {
            ctrl.token.cancel();
            return true;
        }
        false
    }

    /// Отменяет все активные фоновые операции (например, при закрытии главного окна).
    pub fn cancel_all_operations(&self) {
        if let Ok(mut guard) = self.active_operations.lock() {
            for (_key, ctrl) in guard.drain() {
                ctrl.token.cancel();
            }
        }
    }
}
