//! Thin IPC entry point for the video Transcoder tool.
use crate::commands::{TaskbarRunGuard, batch_progress_callback, parse_operation_uuid};
use crate::{
    ConversionResult,
    state::AppState,
    transcoder::{TranscodeOptions, Transcoder},
    with_pause_controller,
};
use std::{path::PathBuf, sync::Arc};
use tauri::{State, WebviewWindow};

/// Starts transcoding with progress scoped to this window and operation UUID.
#[tauri::command]
pub async fn start_transcoding_cmd(
    window: WebviewWindow,
    state: State<'_, AppState>,
    operation_id: String,
    files: Vec<String>,
    options: TranscodeOptions,
) -> Result<Vec<ConversionResult>, String> {
    parse_operation_uuid(&operation_id, "transcoding")?;
    options.validate().map_err(|error| error.to_string())?;
    let lease = state
        .operations
        .try_register_operation(&format!("{}::transcoder:{operation_id}", window.label()))?;
    let taskbar_guard = Arc::new(TaskbarRunGuard::start(state.taskbar.clone()));
    let locator: Arc<dyn crate::ToolLocator> = state.tool_locator.clone();
    let runner: Arc<dyn crate::ProcessRunner> = state.process_runner.clone();
    let service = Transcoder::new(locator, runner, Some(state.statistics.clone()));
    crate::with_tool_log_context("Transcoder", async move {
        let callback = batch_progress_callback(
            window,
            Arc::clone(&taskbar_guard),
            "melcora://transcoding-progress",
            operation_id,
        );
        let result = with_pause_controller(
            lease.pause(),
            service.execute(
                files.into_iter().map(PathBuf::from).collect(),
                options,
                callback,
                lease.token(),
            ),
        )
        .await;
        drop(taskbar_guard);
        result.map_err(|error| {
            tracing::error!(%error, "Transcoding batch failed");
            error.to_string()
        })
    })
    .await
}
