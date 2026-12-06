//! Independent ffprobe and MediaInfo library reports.
use crate::{MediaInfoDetails, ProcessRequest, ProcessRunner, state::AppState};
use std::{path::PathBuf, time::Duration};
use tauri::State;

/// Returns a technical ffprobe report without waiting for additional analysis.
#[tauri::command]
pub async fn analyze_media_info_cmd(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    file_path: String,
) -> Result<MediaInfoDetails, String> {
    crate::with_tool_log_context("MediaInfo", async move {
        let operation = state.operations.try_register_operation(&format!(
            "{}::mediainfo:{}",
            window.label(),
            uuid::Uuid::new_v4()
        ))?;
        state
            .media_probe
            .analyze(&PathBuf::from(&file_path), operation.token())
            .await
            .map_err(|error| {
                tracing::error!(%error, "ffprobe analysis failed");
                error.to_string()
            })
    })
    .await
}

/// Retrieves MediaInfo text in an isolated child process with timeout and cancellation.
#[tauri::command]
pub async fn analyze_native_media_info_cmd(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    file_path: String,
) -> Result<String, String> {
    crate::with_tool_log_context("MediaInfo", async move {
        let operation = state.operations.try_register_operation(&format!("{}::mediainfo:{}", window.label(), uuid::Uuid::new_v4()))?;
        let tools = state.tool_locator.tools_root().map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| state.app_paths.data_directory().join("tools"));
        #[cfg(windows)]
        let library = tools.join("mediainfo").join("MediaInfo.dll");
        #[cfg(target_os = "linux")]
        let library = tools.join("mediainfo").join("libmediainfo.so.0");
        #[cfg(target_os = "macos")]
        let library = tools.join("mediainfo").join("libmediainfo.0.dylib");
        // Packages installed via settings take priority over the read-only bundle.
        let installed_library = state.app_paths.data_directory().join("tools").join("mediainfo")
            .join(library.file_name().ok_or("Failed to resolve MediaInfo library filename")?);
        let library = if tokio::fs::try_exists(&installed_library).await.map_err(|error| error.to_string())? {
            installed_library
        } else { library };
        let path = std::path::absolute(file_path).map_err(|e| e.to_string())?;
        let mut request = ProcessRequest::new(std::env::current_exe().map_err(|e| e.to_string())?, vec![
            "--melcora-mediainfo-helper".to_owned(), library.to_string_lossy().into_owned(), path.to_string_lossy().into_owned(),
        ]);
        request.timeout = Some(Duration::from_secs(120));
        let output = state.process_runner.run_structured(request, operation.token()).await.map_err(|error| {
            tracing::warn!(%error, "Failed to retrieve MediaInfo report"); error.to_string()
        })?;
        if !output.is_success() || output.standard_output.trim().is_empty() {
            tracing::warn!(stderr=%output.standard_error, "Child MediaInfo analyzer exited with an error");
            return Err(format!("MediaInfo unavailable: {}", output.standard_error));
        }
        Ok(output.standard_output)
    }).await
}
