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
use crate::operations::OperationRegistry;
use crate::portable::{AppPaths, PortablePaths};
use crate::process::{ProcessRunner, SystemProcessRunner};
use crate::settings::SettingsStore;
use crate::statistics::StatisticsStore;
use crate::tools::{PortableToolLocator, SystemTaskbarProgress, ToolLocator};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tracing::warn;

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
    /// Каталог и установка доверенных пакетов инструментов.
    pub tool_packages: Arc<crate::tools::packages::ToolPackageManager>,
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
    pub operations: OperationRegistry,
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
                .unwrap_or_else(|_| PortableToolLocator::from_base_dir(paths.data_directory()))
                .with_fallback_tools_directory(paths.data_directory().join("tools")),
        );
        let tool_trait: Arc<dyn ToolLocator> = locator.clone();

        let process_runner = Arc::new(SystemProcessRunner::with_temp_directory(
            paths.temp_directory().to_path_buf(),
        ));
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

        let tool_packages = Arc::new(crate::tools::packages::ToolPackageManager::new(
            paths.data_directory().join("tools"),
        ));
        Self {
            tool_packages,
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
            operations: OperationRegistry::default(),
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
}
