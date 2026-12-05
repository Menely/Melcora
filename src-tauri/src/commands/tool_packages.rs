//! Thin commands for configuring and installing external tool packages.
use crate::state::AppState;
use crate::tools::packages::{ToolPackageProgress, ToolPackagesCatalog};
use std::sync::Arc;
use tauri::{Emitter, Manager, State, WebviewWindow};
use tracing::warn;

/// Returns published tool packages and detected local installations.
#[tauri::command]
pub async fn get_tool_packages_cmd(
    state: State<'_, AppState>,
) -> Result<ToolPackagesCatalog, String> {
    Ok(state.tool_packages.catalog().await)
}
/// Installs a tool package, excluding concurrently running worker operations.
#[tauri::command]
pub async fn install_tool_package_cmd(
    state: State<'_, AppState>,
    window: WebviewWindow,
    id: String,
    operation_id: String,
) -> Result<(), String> {
    let operation_id = uuid::Uuid::parse_str(&operation_id)
        .map_err(|error| format!("Invalid install operation ID: {error}"))?;
    let lease = state
        .operations
        .reserve_tool_install(window.label(), operation_id)?;
    let manager = state.tool_packages.clone();
    let locator = state.tool_locator.clone();
    let runner = state.process_runner.clone();
    // Detached worker owns the lease and staging until completion, even if the window closes.
    // Cancelling the IPC future must not release tools mid-extraction or mid-commit.
    tauri::async_runtime::spawn(async move {
        let events = window.clone();
        let progress = Arc::new(move |mut progress: ToolPackageProgress| {
            progress.operation_id = operation_id.to_string();
            if let Err(error) = events.emit("melcora://tool-package-progress", progress) {
                warn!(%error, "Failed to emit tool package installation progress");
            }
        });
        let result = manager
            .install(&id, lease.token(), progress, &locator, runner.as_ref())
            .await;
        if let Err(error) = &result {
            warn!(id, %error, "Failed to install tool package");
        }
        drop(lease);
        if let Err(error) = window
            .app_handle()
            .emit("melcora://tool-packages-changed", ())
        {
            warn!(%error, "Failed to emit tool packages changed notification");
        }
        result
    })
    .await
    .map_err(|error| format!("Tool installation task failed: {error}"))?
}
/// Cancels a package download before atomic commit begins.
#[tauri::command]
pub async fn cancel_tool_package_cmd(
    state: State<'_, AppState>,
    window: WebviewWindow,
    operation_id: String,
) -> Result<bool, String> {
    let operation_id = uuid::Uuid::parse_str(&operation_id)
        .map_err(|error| format!("Invalid install operation ID: {error}"))?;
    Ok(state.operations.cancel_operation(&format!(
        "__tool_install__:{}:{operation_id}",
        window.label()
    )))
}
