//! `Melcora` Tauri application state: service composition,
//! active operations registry with cancellation tokens, and log ring buffer.

use crate::auth::AuthStore;
use crate::background_remover::BgModelManager;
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

const MAX_LOG_HISTORY: usize = 1000;

/// Shared thread-safe state of the `Melcora` desktop application.
pub struct AppState {
    /// Portable data, temp, and log directories.
    pub paths: Arc<PortablePaths>,
    /// Trait object reference to [`AppPaths`].
    pub app_paths: Arc<dyn AppPaths>,
    /// User settings store.
    pub settings: Arc<SettingsStore>,
    /// Usage statistics and runtime duration counters.
    pub statistics: Arc<StatisticsStore>,
    /// Authentication preset store.
    pub auth_store: Arc<AuthStore>,
    /// Rotating file logging service.
    pub log_service: Arc<FileLogService>,
    /// Portable binary locator under `tools/`.
    pub tool_locator: Arc<PortableToolLocator>,
    /// External CLI process runner with process-tree tracking.
    pub process_runner: Arc<SystemProcessRunner>,
    /// Catalog and installer for trusted tool packages.
    pub tool_packages: Arc<crate::tools::packages::ToolPackageManager>,
    /// Curated ONNX model manager for Background Remover (`models/background-remover/`).
    pub bg_models: Arc<BgModelManager>,
    /// OS taskbar progress indicator.
    pub taskbar: Arc<SystemTaskbarProgress>,
    /// Media file analyzer backed by `ffprobe`.
    pub media_probe: Arc<dyn MediaProbe>,
    /// Container stream extractor service.
    pub stream_extractor: Arc<dyn StreamExtractor>,
    /// Media analyzer and downloader backed by `yt-dlp`.
    pub downloader: Arc<dyn MediaDownloader>,
    /// All available media and document encoders.
    pub encoders: Vec<Arc<dyn MediaEncoder>>,
    /// Ring buffer of recent log entries for the UI (up to 1000 entries).
    pub log_history: Arc<Mutex<VecDeque<LogEntry>>>,
    /// Active background operation controllers keyed by tool (`"converter"`, `"extractor"`, `"downloader"`).
    pub operations: OperationRegistry,
    /// Application startup timestamp used to measure session duration.
    pub started_at: Instant,
}

impl AppState {
    /// Initializes all application services, directories, and encoders.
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
        let auth_store = Arc::new(AuthStore::lazy(&app_paths));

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
        let bg_models = Arc::new(BgModelManager::new(app_paths.clone()));
        Self {
            tool_packages,
            bg_models,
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

    /// Subscribes UI windows and the ring buffer to incoming log entries.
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
                if app_handle.emit("melcora://log-entry", entry).is_err() {
                    // Do not log via tracing inside a LogSink subscriber to avoid recursion.
                }
            }));
    }
}
