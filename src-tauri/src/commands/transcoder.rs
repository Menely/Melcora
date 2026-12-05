//! Thin IPC entry point for the video Transcoder tool.
use crate::{
    ConversionProgress, ConversionResult,
    state::AppState,
    transcoder::{TranscodeOptions, Transcoder},
    with_pause_controller,
};
use serde::Serialize;
use std::{path::PathBuf, sync::Arc};
use tauri::{Emitter, State, WebviewWindow};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranscodeProgress {
    operation_id: String,
    progress: ConversionProgress,
}

/// Starts transcoding with progress scoped to this window and operation UUID.
#[tauri::command]
pub async fn start_transcoding_cmd(
    window: WebviewWindow,
    state: State<'_, AppState>,
    operation_id: String,
    files: Vec<String>,
    options: TranscodeOptions,
) -> Result<Vec<ConversionResult>, String> {
    uuid::Uuid::parse_str(&operation_id)
        .map_err(|_| "Invalid transcoding operation identifier".to_owned())?;
    options.validate().map_err(|error| error.to_string())?;
    let lease = state
        .operations
        .try_register_operation(&format!("{}::transcoder:{operation_id}", window.label()))?;
    let locator: Arc<dyn crate::ToolLocator> = state.tool_locator.clone();
    let runner: Arc<dyn crate::ProcessRunner> = state.process_runner.clone();
    let service = Transcoder::new(locator, runner, Some(state.statistics.clone()));
    crate::with_tool_log_context("Transcoder", async move {
        let events = window.clone();
        let callback: crate::ProgressCallback<ConversionProgress> = Arc::new(move |progress| {
            if let Err(error) = events.emit(
                "melcora://transcoding-progress",
                TranscodeProgress {
                    operation_id: operation_id.clone(),
                    progress,
                },
            ) {
                tracing::warn!(%error,"Failed to deliver transcoding progress");
            }
        });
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
        result.map_err(|error| {
            tracing::error!(%error,"Transcoding batch failed");
            error.to_string()
        })
    })
    .await
}
