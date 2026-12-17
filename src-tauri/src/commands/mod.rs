//! Shared Tauri shell commands: bootstrap state, settings,
//! statistics, event log history, and background operation control.

pub mod background_remover;
pub mod converter;
pub mod downloader;
pub mod extractor;
pub mod mediainfo;
pub mod photo_master;
pub mod shell;
pub mod tool_packages;
pub mod transcoder;
pub mod windows;

use crate::portable::storage::{StorageReport, build_storage_report};
use crate::portable::{
    load_portable_backdrop_data_url, remove_portable_backdrop_images, store_portable_backdrop_image,
};
use crate::state::AppState;
use crate::tools::{TaskbarProgress, TaskbarProgressState};
use crate::window::{apply_appearance_to_all_windows, apply_window_appearance};
use crate::{
    AppSettings, StatisticsData, ToolCategoryInfo, ToolDefinition, all_tools, home_categories,
};
use crate::{LogEntry, ToolLocator};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tracing::{info, warn};

/// Unified window-scoped progress envelope emitted by all tool commands.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OperationProgressEvent<P> {
    pub(crate) operation_id: String,
    pub(crate) progress: P,
}

/// Parses and validates an operation identifier provided by the UI.
pub(crate) fn parse_operation_uuid(raw: &str, tool: &str) -> Result<uuid::Uuid, String> {
    uuid::Uuid::parse_str(raw).map_err(|_| format!("Invalid {tool} operation identifier"))
}

/// Emits a progress event exclusively to the calling window wrapped with `operationId`.
pub(crate) fn emit_window_progress<P: Serialize + Clone>(
    window: &WebviewWindow,
    event: &str,
    operation_id: &str,
    progress: P,
) {
    let payload = OperationProgressEvent {
        operation_id: operation_id.to_owned(),
        progress,
    };
    if let Err(error) = window.app_handle().emit_to(window.label(), event, payload) {
        warn!(%error, event, window = %window.label(), "Failed to deliver operation progress");
    }
}

/// Builds a shared progress callback updating OS taskbar progress and emitting to the owner window.
pub(crate) fn batch_progress_callback(
    window: WebviewWindow,
    taskbar: Arc<TaskbarRunGuard>,
    event: &'static str,
    operation_id: String,
) -> crate::ProgressCallback<crate::ConversionProgress> {
    Arc::new(move |progress| {
        taskbar.update(
            progress
                .overall_percent
                .unwrap_or(progress.percent_complete),
        );
        emit_window_progress(&window, event, &operation_id, progress);
    })
}

/// RAII guard that binds OS taskbar progress to the lifetime of a tool run.
pub(crate) struct TaskbarRunGuard {
    taskbar: Arc<dyn TaskbarProgress>,
}

impl TaskbarRunGuard {
    pub(crate) fn start(taskbar: Arc<dyn TaskbarProgress>) -> Self {
        taskbar.set_progress_state(TaskbarProgressState::Normal);
        taskbar.set_progress_percent(0.0);
        Self { taskbar }
    }

    pub(crate) fn update(&self, percent: f64) {
        if percent.is_finite() {
            self.taskbar.set_progress_percent(percent.clamp(0.0, 100.0));
        }
    }
}

impl Drop for TaskbarRunGuard {
    fn drop(&mut self) {
        self.taskbar.reset();
    }
}

fn is_taskbar_operation(key: &str) -> bool {
    [
        "::converter:",
        "::extractor:",
        "::downloader:",
        "::transcoder:",
        "::photomaster:",
        "::bgremover:",
    ]
    .iter()
    .any(|segment| key.contains(segment))
}

/// Initial application state snapshot captured when launching a UI window.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapState {
    /// Current application settings.
    pub settings: AppSettings,
    /// Monotonic revision of `settings` for rejecting stale event snapshots.
    pub settings_revision: u64,
    /// Launch and processed file statistics.
    pub statistics: StatisticsData,
    /// Full list of tools (active and placeholders).
    pub tools: Vec<ToolDefinition>,
    /// Tool categories for the home showcase.
    pub categories: Vec<ToolCategoryInfo>,
    /// Availability of `qaac64` on the current OS.
    pub has_qaac: bool,
    /// Current operating system family (`windows`, `macos`, `linux`).
    pub os_family: &'static str,
    /// Whether the system window backdrop translucency effect is active.
    pub backdrop_active: bool,
    /// Application version from the manifest.
    pub app_version: &'static str,
    /// Path to the temporary files directory.
    pub temp_dir: String,
    /// Path to the logs directory.
    pub logs_dir: String,
    /// Actual storage directories and portability boundaries for this run.
    pub storage: StorageReport,
}

/// Versioned settings payload broadcast on `melcora://settings-changed`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsChangedPayload {
    /// Committed application settings snapshot.
    pub settings: AppSettings,
    /// Monotonic revision assigned when the snapshot was committed.
    pub revision: u64,
}

/// Returns the complete initial data bundle for initializing the UI shell.
#[tauri::command]
pub fn get_bootstrap_state_cmd(app: AppHandle, state: State<'_, AppState>) -> BootstrapState {
    let (settings, settings_revision) = state.settings.snapshot_with_revision();
    let backdrop_active = app.get_webview_window("main").is_some_and(|win| {
        apply_window_appearance(
            &win,
            settings.selected_theme_index,
            settings.selected_backdrop_index,
            settings.backdrop_intensity,
        )
    });

    BootstrapState {
        settings,
        settings_revision,
        statistics: state.statistics.snapshot(),
        tools: all_tools().to_vec(),
        categories: home_categories(),
        has_qaac: state.tool_locator.has_qaac(),
        os_family: std::env::consts::OS,
        backdrop_active,
        app_version: crate::app_version(),
        temp_dir: state.app_paths.temp_directory().display().to_string(),
        logs_dir: state.paths.logs_directory().display().to_string(),
        storage: build_storage_report(&state.paths, state.tool_locator.tools_root(), &app),
    }
}

/// Saves updated settings to `settings.json` and applies theme/backdrop to all windows.
#[tauri::command]
pub async fn save_settings_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
    base_settings: Option<AppSettings>,
) -> Result<(AppSettings, bool, u64), String> {
    let main_win = app.get_webview_window("main");
    let mut settings = settings;
    if settings.remember_window_size {
        let current = state.settings.snapshot();
        if current.remember_window_size {
            settings.window_width = current.window_width;
            settings.window_height = current.window_height;
            settings.window_x = current.window_x;
            settings.window_y = current.window_y;
        } else if let Some(window) = main_win.as_ref() {
            let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
            if let Ok(size) = window.inner_size() {
                settings.window_width = (f64::from(size.width) / scale).round() as i32;
                settings.window_height = (f64::from(size.height) / scale).round() as i32;
            }
            if let Ok(position) = window.outer_position() {
                settings.window_x = (f64::from(position.x) / scale).round() as i32;
                settings.window_y = (f64::from(position.y) / scale).round() as i32;
            }
        }
    }
    let store = Arc::clone(&state.settings);
    let (updated, revision) = tokio::task::spawn_blocking(move || {
        if let Some(base) = base_settings {
            store.merge_snapshot_with_revision(&base, &settings)
        } else {
            store.update_with_revision(|cfg| *cfg = settings)
        }
    })
    .await
    .map_err(|error| format!("Settings worker failed: {error}"))?
    .map_err(|error| error.to_string())?;

    let backdrop_active = apply_appearance_to_all_windows(
        &app,
        updated.selected_theme_index,
        updated.selected_backdrop_index,
        updated.backdrop_intensity,
    );
    let payload = SettingsChangedPayload {
        settings: updated.clone(),
        revision,
    };
    if let Err(err) = app.emit("melcora://settings-changed", &payload) {
        warn!(error = %err, "Failed to synchronize window settings");
    }
    Ok((updated, backdrop_active, revision))
}

/// Immediately applies a theme and backdrop effect preview to all open windows.
#[tauri::command]
pub fn apply_appearance_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    theme_index: i32,
    backdrop_index: i32,
    backdrop_intensity: Option<i32>,
) -> bool {
    let intensity =
        backdrop_intensity.unwrap_or_else(|| state.settings.snapshot().backdrop_intensity);
    apply_appearance_to_all_windows(&app, theme_index, backdrop_index, intensity)
}

/// Returns the accumulated log entry history (up to the last 1000 lines).
#[tauri::command]
pub fn get_logs_history_cmd(state: State<'_, AppState>) -> Vec<LogEntry> {
    state
        .log_history
        .lock()
        .map(|guard| guard.iter().cloned().collect())
        .unwrap_or_default()
}

/// Returns a snapshot of application usage statistics.
#[tauri::command]
pub fn get_statistics_cmd(state: State<'_, AppState>) -> StatisticsData {
    state.statistics.snapshot()
}

/// Records a tool launch in statistics.
#[tauri::command]
pub async fn register_tool_launch_cmd(
    state: State<'_, AppState>,
    tag: Option<String>,
) -> Result<(), String> {
    let statistics = Arc::clone(&state.statistics);
    tokio::task::spawn_blocking(move || statistics.register_tool_launch_for(tag.as_deref()))
        .await
        .map_err(|error| format!("Statistics worker failed: {error}"))?
        .map_err(|error| error.to_string())
}

/// Resets all accumulated statistics and returns the updated snapshot.
#[tauri::command]
pub async fn reset_statistics_cmd(state: State<'_, AppState>) -> Result<StatisticsData, String> {
    let statistics = Arc::clone(&state.statistics);
    tokio::task::spawn_blocking(move || statistics.reset())
        .await
        .map_err(|error| format!("Statistics worker failed: {error}"))?
        .map_err(|error| error.to_string())
}

/// Pauses an active operation and freezes its child processes.
#[tauri::command]
pub fn pause_operation_cmd(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    key: String,
    operation_id: String,
) -> bool {
    let key = format!("{}::{key}:{operation_id}", window.label());

    let paused = state.operations.pause_operation(&key);
    if paused {
        if is_taskbar_operation(&key) {
            state
                .taskbar
                .set_progress_state(TaskbarProgressState::Paused);
        }
        info!(operation = %key, "Operation paused");
    }
    paused
}

/// Resumes a paused operation and its child processes.
#[tauri::command]
pub fn resume_operation_cmd(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    key: String,
    operation_id: String,
) -> bool {
    let key = format!("{}::{key}:{operation_id}", window.label());

    let resumed = state.operations.resume_operation(&key);
    if resumed {
        if is_taskbar_operation(&key) {
            state
                .taskbar
                .set_progress_state(TaskbarProgressState::Normal);
        }
        info!(operation = %key, "Operation resumed");
    }
    resumed
}

/// Cancels an active operation by key (`"converter"`, `"extractor"`, `"downloader"`).
#[tauri::command]
pub fn cancel_operation_cmd(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    key: String,
    operation_id: String,
) -> bool {
    let key = format!("{}::{key}:{operation_id}", window.label());
    let cancelled = state.operations.cancel_operation(&key);
    if cancelled {
        info!(operation = %key, "Operation cancellation requested by user");
    }
    cancelled
}

/// Saves the selected file as a portable backdrop image and returns `(AppSettings, data_url)`.
#[tauri::command]
pub async fn set_backdrop_image_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    source_path: String,
) -> Result<(AppSettings, String), String> {
    let app_paths = Arc::clone(&state.app_paths);
    let src = PathBuf::from(&source_path);
    let (stored_name, data_url) = tokio::task::spawn_blocking(move || {
        store_portable_backdrop_image(app_paths.as_ref(), &src)
    })
    .await
    .map_err(|err| format!("Background wallpaper save failed: {err}"))?
    .map_err(|err| err.to_string())?;

    let store = Arc::clone(&state.settings);
    let stored = stored_name.clone();
    let updated = tokio::task::spawn_blocking(move || {
        store.update(|cfg| cfg.backdrop_image_path = stored.clone())
    })
    .await
    .map_err(|error| format!("Settings worker failed: {error}"))?
    .map_err(|error| error.to_string())?;

    if let Err(err) = app.emit("melcora://backdrop-image-changed", ()) {
        warn!(error = %err, "Failed to broadcast backdrop image change event");
    }
    info!(file = %stored_name, "Custom backdrop image set");
    Ok((updated, data_url))
}

/// Loads the stored portable backdrop image as a `data:` URL.
#[tauri::command]
pub async fn get_backdrop_image_data_cmd(
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let stored_ref = state.settings.snapshot().backdrop_image_path;
    if stored_ref.trim().is_empty() {
        return Ok(None);
    }
    let app_paths = Arc::clone(&state.app_paths);
    tokio::task::spawn_blocking(move || {
        load_portable_backdrop_data_url(app_paths.as_ref(), &stored_ref)
    })
    .await
    .map_err(|err| format!("Failed to read backdrop image: {err}"))?
    .map_err(|err| err.to_string())
}

/// Removes the portable backdrop image and clears its path in settings.
#[tauri::command]
pub async fn clear_backdrop_image_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let app_paths = Arc::clone(&state.app_paths);
    tokio::task::spawn_blocking(move || remove_portable_backdrop_images(app_paths.as_ref()))
        .await
        .map_err(|err| format!("Failed to delete backdrop image: {err}"))?;

    let store = Arc::clone(&state.settings);
    let updated =
        tokio::task::spawn_blocking(move || store.update(|cfg| cfg.backdrop_image_path.clear()))
            .await
            .map_err(|error| format!("Settings worker failed: {error}"))?
            .map_err(|error| error.to_string())?;

    if let Err(err) = app.emit("melcora://backdrop-image-changed", ()) {
        warn!(error = %err, "Failed to broadcast backdrop image removal event");
    }
    info!("Custom backdrop image removed");
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingTaskbar {
        events: Mutex<Vec<String>>,
    }

    impl TaskbarProgress for RecordingTaskbar {
        fn set_progress_value(&self, current: u64, total: u64) {
            if let Ok(mut guard) = self.events.lock() {
                guard.push(format!("value:{current}/{total}"));
            }
        }

        fn set_progress_percent(&self, percent: f64) {
            if let Ok(mut guard) = self.events.lock() {
                guard.push(format!("percent:{percent:.0}"));
            }
        }

        fn set_progress_state(&self, state: TaskbarProgressState) {
            if let Ok(mut guard) = self.events.lock() {
                guard.push(format!("state:{state:?}"));
            }
        }

        fn reset(&self) {
            if let Ok(mut guard) = self.events.lock() {
                guard.push("reset".to_owned());
            }
        }
    }

    #[test]
    fn parse_operation_uuid_accepts_uuid_and_rejects_garbage() {
        let raw = uuid::Uuid::new_v4().to_string();
        assert!(parse_operation_uuid(&raw, "extractor").is_ok());
        let err = parse_operation_uuid("not-a-uuid", "extractor").err();
        assert_eq!(
            err.as_deref(),
            Some("Invalid extractor operation identifier")
        );
    }

    #[test]
    fn taskbar_operation_filter_covers_all_tools_and_excludes_probes() {
        assert!(is_taskbar_operation("main::converter:id"));
        assert!(is_taskbar_operation("main::extractor:id"));
        assert!(is_taskbar_operation("main::downloader:id"));
        assert!(is_taskbar_operation("tool-a::transcoder:id"));
        assert!(is_taskbar_operation("main::photomaster:id"));
        assert!(is_taskbar_operation("main::bgremover:id"));
        assert!(!is_taskbar_operation("main::extractor-probe:id"));
        assert!(!is_taskbar_operation("main::mediainfo:id"));
    }

    #[test]
    fn taskbar_run_guard_starts_updates_and_resets_on_drop() {
        let taskbar = Arc::new(RecordingTaskbar::default());
        {
            let guard = TaskbarRunGuard::start(taskbar.clone());
            guard.update(140.0);
            guard.update(-5.0);
        }
        let recorded = taskbar
            .events
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        assert_eq!(
            recorded,
            vec![
                "state:Normal",
                "percent:0",
                "percent:100",
                "percent:0",
                "reset"
            ]
        );
    }
}
