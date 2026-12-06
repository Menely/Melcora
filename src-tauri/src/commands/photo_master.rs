//! Thin IPC entry point for the Photo Master batch image tool.
use crate::{
    ConversionProgress, ConversionResult,
    photo_master::{PhotoMasterJobInput, PhotoMasterOptions, PhotoMasterService},
    state::AppState,
    with_pause_controller,
};
use serde::Serialize;
use std::sync::Arc;
use tauri::{Emitter, State, WebviewWindow};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PhotoMasterProgressEvent {
    operation_id: String,
    progress: ConversionProgress,
}

/// Starts batch image processing with progress scoped to this window and operation UUID.
#[tauri::command]
pub async fn start_photo_master_cmd(
    window: WebviewWindow,
    state: State<'_, AppState>,
    operation_id: String,
    items: Vec<PhotoMasterJobInput>,
    options: PhotoMasterOptions,
) -> Result<Vec<ConversionResult>, String> {
    uuid::Uuid::parse_str(&operation_id)
        .map_err(|_| "Invalid Photo Master operation identifier".to_owned())?;
    options.validate().map_err(|error| error.to_string())?;
    let lease = state
        .operations
        .try_register_operation(&format!("{}::photomaster:{operation_id}", window.label()))?;
    let locator: Arc<dyn crate::ToolLocator> = state.tool_locator.clone();
    let runner: Arc<dyn crate::ProcessRunner> = state.process_runner.clone();
    let service = PhotoMasterService::new(locator, runner, Some(state.statistics.clone()));
    crate::with_tool_log_context("PhotoMaster", async move {
        let events = window.clone();
        let callback: crate::ProgressCallback<ConversionProgress> = Arc::new(move |progress| {
            if let Err(error) = events.emit(
                "melcora://photomaster-progress",
                PhotoMasterProgressEvent {
                    operation_id: operation_id.clone(),
                    progress,
                },
            ) {
                tracing::warn!(%error, "Failed to deliver Photo Master progress");
            }
        });
        let result = with_pause_controller(
            lease.pause(),
            service.execute(items, options, callback, lease.token()),
        )
        .await;
        result.map_err(|error| {
            tracing::error!(%error, "Photo Master batch failed");
            error.to_string()
        })
    })
    .await
}
