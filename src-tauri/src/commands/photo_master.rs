//! Thin IPC entry point for the Photo Master batch image tool.
use crate::commands::{TaskbarRunGuard, batch_progress_callback, parse_operation_uuid};
use crate::{
    ConversionResult,
    photo_master::{PhotoMasterJobInput, PhotoMasterOptions, PhotoMasterService},
    state::AppState,
    with_pause_controller,
};
use std::sync::Arc;
use tauri::{State, WebviewWindow};

/// Starts batch image processing with progress scoped to this window and operation UUID.
#[tauri::command]
pub async fn start_photo_master_cmd(
    window: WebviewWindow,
    state: State<'_, AppState>,
    operation_id: String,
    items: Vec<PhotoMasterJobInput>,
    options: PhotoMasterOptions,
) -> Result<Vec<ConversionResult>, String> {
    parse_operation_uuid(&operation_id, "Photo Master")?;
    options.validate().map_err(|error| error.to_string())?;
    let lease = state
        .operations
        .try_register_operation(&format!("{}::photomaster:{operation_id}", window.label()))?;
    let taskbar_guard = Arc::new(TaskbarRunGuard::start(state.taskbar.clone()));
    let locator: Arc<dyn crate::ToolLocator> = state.tool_locator.clone();
    let runner: Arc<dyn crate::ProcessRunner> = state.process_runner.clone();
    let service = PhotoMasterService::new(locator, runner, Some(state.statistics.clone()));
    crate::with_tool_log_context("PhotoMaster", async move {
        let callback = batch_progress_callback(
            window,
            Arc::clone(&taskbar_guard),
            "melcora://photomaster-progress",
            operation_id,
        );
        let result = with_pause_controller(
            lease.pause(),
            service.execute(items, options, callback, lease.token()),
        )
        .await;
        drop(taskbar_guard);
        result.map_err(|error| {
            tracing::error!(%error, "Photo Master batch failed");
            error.to_string()
        })
    })
    .await
}
