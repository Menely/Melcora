//! Thin IPC entry points for the Background Remover tool and its ONNX model manager.

use crate::background_remover::{
    BackgroundRemoverOptions, BackgroundRemoverService, BgModelInfo, BgModelProgress,
};
use crate::state::AppState;
use crate::{ConversionProgress, ConversionResult, with_pause_controller};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, State, WebviewWindow};
use tracing::{error, warn};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BgRemovalProgressEvent {
    operation_id: String,
    progress: ConversionProgress,
}

/// Lists curated `rembg` ONNX models and their download status on disk.
#[tauri::command]
pub async fn list_bg_models_cmd(state: State<'_, AppState>) -> Result<Vec<BgModelInfo>, String> {
    let models = Arc::clone(&state.bg_models);
    tokio::task::spawn_blocking(move || models.list_models())
        .await
        .map_err(|err| format!("Model list worker failed: {err}"))
}

/// Downloads an allowlisted `rembg` ONNX model into `models/background-remover/`.
#[tauri::command]
pub async fn download_bg_model_cmd(
    window: WebviewWindow,
    state: State<'_, AppState>,
    model_id: String,
    operation_id: String,
) -> Result<BgModelInfo, String> {
    let op_uuid = uuid::Uuid::parse_str(&operation_id)
        .map_err(|_| "Invalid model download operation identifier".to_owned())?;
    let lease = state
        .operations
        .try_register_operation(&format!("{}::bg-model-download:{op_uuid}", window.label()))?;
    let models = Arc::clone(&state.bg_models);
    tauri::async_runtime::spawn(async move {
        let events = window.clone();
        let op_str = op_uuid.to_string();
        let progress = Arc::new(move |mut payload: BgModelProgress| {
            payload.operation_id = op_str.clone();
            if let Err(err) = events.emit("melcora://bg-model-progress", payload) {
                warn!(%err, "Failed to emit Background Remover model progress");
            }
        });
        let outcome = crate::with_tool_log_context("BackgroundRemover", async move {
            models
                .download_model(&model_id, progress, lease.token())
                .await
        })
        .await;
        if let Err(err) = &outcome {
            error!(%err, "Background Remover model download failed");
        }
        outcome.map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| format!("Model download worker failed: {err}"))?
}

/// Removes a downloaded `rembg` ONNX model from `models/background-remover/`.
#[tauri::command]
pub async fn delete_bg_model_cmd(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    let models = Arc::clone(&state.bg_models);
    tokio::task::spawn_blocking(move || models.delete_model(&model_id))
        .await
        .map_err(|err| format!("Model delete worker failed: {err}"))?
        .map_err(|err| err.to_string())
}

/// Starts batch background removal scoped to the calling window and operation UUID.
#[tauri::command]
pub async fn start_background_removal_cmd(
    window: WebviewWindow,
    state: State<'_, AppState>,
    operation_id: String,
    files: Vec<PathBuf>,
    options: BackgroundRemoverOptions,
) -> Result<Vec<ConversionResult>, String> {
    uuid::Uuid::parse_str(&operation_id)
        .map_err(|_| "Invalid Background Remover operation identifier".to_owned())?;
    options.validate().map_err(|err| err.to_string())?;
    let lease = state
        .operations
        .try_register_operation(&format!("{}::bgremover:{operation_id}", window.label()))?;

    let service = BackgroundRemoverService::new(
        state.tool_locator.clone(),
        state.process_runner.clone(),
        state.app_paths.clone(),
        Arc::clone(&state.bg_models),
        Some(Arc::clone(&state.statistics)),
    );

    crate::with_tool_log_context("BackgroundRemover", async move {
        let events = window.clone();
        let callback: crate::ProgressCallback<ConversionProgress> = Arc::new(move |progress| {
            if let Err(err) = events.emit(
                "melcora://bg-removal-progress",
                BgRemovalProgressEvent {
                    operation_id: operation_id.clone(),
                    progress,
                },
            ) {
                warn!(%err, "Failed to emit Background Remover progress");
            }
        });
        with_pause_controller(
            lease.pause(),
            service.remove_backgrounds(files, options, callback, lease.token()),
        )
        .await
        .map_err(|err| {
            error!(%err, "Background Remover batch failed");
            err.to_string()
        })
    })
    .await
}
