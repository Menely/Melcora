//! Tauri commands for the Converter tool: batch planning and encoding.

use crate::ConversionResult;
use crate::commands::{emit_window_progress, parse_operation_uuid};
use crate::state::AppState;
use crate::{
    ConversionOptions, ConversionOrchestrator, ConversionPlan, build_conversion_plan,
    with_pause_controller,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use tracing::{error, info};

/// Extended description of a file item in the conversion queue.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFileEntry {
    /// Absolute path to the file.
    pub path: String,
    /// File name.
    pub name: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Formatted file size (`MB`/`GB`).
    pub size_formatted: String,
    /// Category (`Video`, `Audio`, `Document`, `Image`).
    pub category: crate::FileCategory,
}

/// Builds a conversion plan from the file list and UI options.
#[tauri::command]
pub fn build_conversion_plan_cmd(files: Vec<String>, options: ConversionOptions) -> ConversionPlan {
    let paths: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
    build_conversion_plan(&paths, &options)
}

/// Starts batch conversion and emits progress to `melcora://conversion-progress`.
#[tauri::command]
pub async fn start_conversion_cmd(
    window: tauri::WebviewWindow,
    operation_id: String,
    state: State<'_, AppState>,
    files: Vec<String>,
    options: ConversionOptions,
) -> Result<Vec<ConversionResult>, String> {
    parse_operation_uuid(&operation_id, "converter")?;
    crate::with_tool_log_context("Converter", async move {
        let paths: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
        let plan = build_conversion_plan(&paths, &options);
        if plan.total_jobs() == 0 {
            return Ok(Vec::new());
        }

        let operation = state
            .operations
            .try_register_operation(&format!("{}::converter:{operation_id}", window.label()))?;
        let token = operation.token();
        let pause = operation.pause();
        let taskbar: Arc<dyn crate::TaskbarProgress> = state.taskbar.clone();
        let orchestrator = ConversionOrchestrator::new(
            state.encoders.clone(),
            taskbar,
            Some(Arc::clone(&state.statistics)),
        );

        info!("Starting batch conversion (jobs: {})", plan.total_jobs());

        let events_window = window.clone();
        let op_id = operation_id.clone();
        let cb: crate::ProgressCallback<crate::ConversionProgress> = Arc::new(move |report| {
            emit_window_progress(
                &events_window,
                "melcora://conversion-progress",
                &op_id,
                report,
            );
        });

        let result =
            with_pause_controller(pause, orchestrator.execute_plan(&plan, cb, token)).await;
        drop(operation);

        match result {
            Ok(list) => Ok(list),
            Err(err) => {
                error!("Batch conversion failed: {err}");
                Err(err.to_string())
            }
        }
    })
    .await
}
