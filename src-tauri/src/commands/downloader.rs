//! Tauri commands for the Downloader tool and auth preset store.

use crate::commands::{TaskbarRunGuard, emit_window_progress, parse_operation_uuid};
use crate::state::AppState;
use crate::{AuthPreset, DownloadProgress, DownloadRequest, VideoMetadata};
use crate::{
    DownloadFlagsOptions, GroupedMediaFormats, audio_format_arg, estimate_total_size_mb,
    format_download_progress, group_formats,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::State;
use tracing::{error, info};

/// Result of analyzing a media URL with grouped formats.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzedDownloadPayload {
    /// Video metadata (`title`, `channel`, `duration`, `thumbnail_url`).
    pub metadata: VideoMetadata,
    /// Grouped and sorted video, audio, and subtitle formats.
    pub grouped: GroupedMediaFormats,
}

/// Media download request from the UI.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadCommandRequest {
    /// Target video or manifest URL.
    pub url: String,
    /// Output directory.
    pub output_directory: String,
    /// Format selector for `yt-dlp` (`-f`).
    pub format_selector: String,
    /// Download mode (`0` - video+audio, `1` - audio only, `2` - video+subtitles).
    pub download_type_index: i32,
    /// Audio format index for conversion (`0` - mp3, `1` - m4a, `2` - flac).
    pub audio_format_index: i32,
    /// Selected video format extension (`mp4`, `webm`, `mkv`).
    pub video_extension: Option<String>,
    /// Selected subtitle language code.
    pub subtitle_language: Option<String>,
    /// Whether the subtitles are auto-generated rather than author-provided.
    pub subtitle_is_auto: bool,
    /// Mux subtitles into an MKV container.
    pub pack_subs_into_mkv: bool,
    /// Embed metadata and thumbnail into the downloaded file.
    pub embed_metadata: bool,
    /// Whether to authenticate using the selected preset.
    pub is_auth_enabled: bool,
    /// Whether to use cookies from a browser.
    pub use_browser_cookies: bool,
    /// Selected browser index.
    pub selected_browser_index: i32,
}

/// Frontend snapshot of the auth preset store state.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStateDto {
    /// List of presets.
    pub presets: Vec<AuthPreset>,
    /// Active preset index (`-1` if none selected).
    pub selected_index: i32,
}

/// Analyzes a URL via `yt-dlp` and returns metadata with grouped formats.
#[tauri::command]
pub async fn analyze_download_url_cmd(
    window: tauri::WebviewWindow,
    operation_id: String,
    state: State<'_, AppState>,
    url: String,
    is_auth_enabled: bool,
    use_browser_cookies: bool,
    selected_browser_index: i32,
) -> Result<AnalyzedDownloadPayload, String> {
    parse_operation_uuid(&operation_id, "download analysis")?;
    crate::with_tool_log_context("Downloader", async move {
        let operation = state.operations.try_register_operation(&format!(
            "{}::downloader-analyze:{operation_id}",
            window.label()
        ))?;
        let token = operation.token();
        let prepared = crate::downloader::flags::prepare_extra_flags(
            state.app_paths.temp_directory(),
            &state.auth_store,
            is_auth_enabled,
            use_browser_cookies,
            selected_browser_index,
        )
        .map_err(|error| error.to_string())?;
        let extra = prepared.flags.clone();
        let extra_opt = (!extra.is_empty()).then_some(extra);

        info!(
            "Analyzing URL: {}",
            crate::process::buffer::redact_url(&url)
        );
        let fetch = state
            .downloader
            .fetch_info(&url, extra_opt.as_deref(), token.clone());
        tokio::pin!(fetch);
        let metadata_res = tokio::select! {
            result = &mut fetch => result,
            () = tokio::time::sleep(Duration::from_secs(35)) => {
                token.cancel();
                fetch.await
            }
        };

        match metadata_res {
            Ok(metadata) => {
                info!(
                    "Fetched formats for \"{}\" (formats: {}, subtitles: {})",
                    metadata.title,
                    metadata.formats.len(),
                    metadata.subtitles.len()
                );
                let grouped = group_formats(&metadata);
                Ok(AnalyzedDownloadPayload { metadata, grouped })
            }
            Err(err) => {
                error!(
                    "Failed to analyze URL ({}): {}",
                    crate::process::buffer::redact_url(&url),
                    crate::process::buffer::redact_urls(&err.to_string())
                );
                Err(err.to_string())
            }
        }
    })
    .await
}

/// Downloads media via `yt-dlp` while streaming progress to the UI and taskbar.
#[tauri::command]
pub async fn start_download_cmd(
    window: tauri::WebviewWindow,
    operation_id: String,
    state: State<'_, AppState>,
    request: DownloadCommandRequest,
) -> Result<(), String> {
    parse_operation_uuid(&operation_id, "download")?;
    crate::with_tool_log_context("Downloader", async move {
        let operation = state
            .operations
            .try_register_operation(&format!("{}::downloader:{operation_id}", window.label()))?;
        let token = operation.token();
        let (_prepared, dl_req) = prepare_download_job(&state, &request)?;
        let taskbar_guard = Arc::new(TaskbarRunGuard::start(state.taskbar.clone()));

        info!(
            "Starting download: {}",
            crate::process::buffer::redact_url(&request.url)
        );

        let cb = build_download_progress_cb(window, Arc::clone(&taskbar_guard), operation_id);
        let dl_category = match request.download_type_index {
            0 => "Video",
            1 => "Audio",
            2 => "Subtitles",
            _ => "Other",
        };

        let res = state.downloader.download(dl_req, cb, token).await;
        drop(taskbar_guard);
        drop(operation);

        handle_download_outcome(&state, &request.url, dl_category, res)
    })
    .await
}

fn prepare_download_job(
    state: &AppState,
    request: &DownloadCommandRequest,
) -> Result<(crate::downloader::flags::PreparedFlags, DownloadRequest), String> {
    let prepared = crate::downloader::flags::prepare_download_flags(
        state.app_paths.temp_directory(),
        &state.auth_store,
        &DownloadFlagsOptions {
            download_type_index: request.download_type_index,
            video_extension: request.video_extension.as_deref(),
            subtitle_language: request.subtitle_language.as_deref(),
            subtitle_is_auto: request.subtitle_is_auto,
            pack_subs_into_mkv: request.pack_subs_into_mkv,
            embed_metadata: request.embed_metadata,
            is_auth_enabled: request.is_auth_enabled,
            use_browser_cookies: request.use_browser_cookies,
            selected_browser_index: request.selected_browser_index,
        },
    )
    .map_err(|error| error.to_string())?;
    let extra = prepared.flags.clone();
    let audio_convert_format = (request.download_type_index == 1)
        .then(|| audio_format_arg(request.audio_format_index).to_string());
    let dl_req = DownloadRequest {
        url: request.url.clone(),
        output_directory: PathBuf::from(&request.output_directory),
        format_selector: request.format_selector.clone(),
        audio_convert_format,
        extra_flags: (!extra.is_empty()).then_some(extra),
    };
    Ok((prepared, dl_req))
}

fn build_download_progress_cb(
    window: tauri::WebviewWindow,
    taskbar: Arc<TaskbarRunGuard>,
    operation_id: String,
) -> crate::ProgressCallback<DownloadProgress> {
    Arc::new(move |report| {
        taskbar.update(report.percent);
        emit_window_progress(
            &window,
            "melcora://download-progress",
            &operation_id,
            report,
        );
    })
}

fn handle_download_outcome(
    state: &AppState,
    raw_url: &str,
    dl_category: &str,
    res: crate::Result<()>,
) -> Result<(), String> {
    match res {
        Ok(()) => {
            if let Err(err) = state.statistics.record_operation_batch(
                crate::StatsOperationKind::Download,
                1,
                0,
                0,
                &[(dl_category, 1)],
            ) {
                tracing::warn!("Failed to update download statistics: {err}");
            }
            Ok(())
        }
        Err(err) => {
            if !matches!(err, crate::MelcoraError::Cancelled)
                && let Err(stat_err) = state.statistics.record_operation_batch(
                    crate::StatsOperationKind::Download,
                    0,
                    1,
                    0,
                    &[],
                )
            {
                tracing::warn!("Failed to record download failure in statistics: {stat_err}");
            }
            error!(
                "Download failed ({}): {}",
                crate::process::buffer::redact_url(raw_url),
                crate::process::buffer::redact_urls(&err.to_string())
            );
            Err(err.to_string())
        }
    }
}

/// Returns the current list of auth presets and the selected preset index.
#[tauri::command]
pub fn get_auth_state_cmd(state: State<'_, AppState>) -> AuthStateDto {
    let (presets, selected_index) = state.auth_store.snapshot();
    AuthStateDto {
        presets,
        selected_index,
    }
}

/// Saves the updated auth presets to the encrypted `auth_data.json` store.
#[tauri::command]
pub async fn save_auth_state_cmd(
    state: State<'_, AppState>,
    payload: AuthStateDto,
) -> Result<(), String> {
    let store = Arc::clone(&state.auth_store);
    tokio::task::spawn_blocking(move || {
        store
            .replace_and_save(payload.presets, payload.selected_index)
            .map_err(|err| {
                error!("Failed to save auth presets: {err}");
                err.to_string()
            })
    })
    .await
    .map_err(|error| {
        error!(error = %error, "Auth preset save task failed");
        format!("Failed to complete saving auth presets: {error}")
    })?
}

/// Formats download progress and estimates total size in MB.
#[tauri::command]
pub fn format_download_summary_cmd(
    percent: f64,
    total_size: String,
    video: Option<crate::VideoFormat>,
    audio: Option<crate::VideoFormat>,
) -> (String, f64) {
    (
        format_download_progress(percent, &total_size),
        estimate_total_size_mb(video.as_ref(), audio.as_ref()),
    )
}
