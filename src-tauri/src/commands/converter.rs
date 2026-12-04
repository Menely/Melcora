//! Tauri-команды инструмента «Конвертер»: планирование и пакетное кодирование.

use crate::ConversionResult;
use crate::state::AppState;
use crate::{
    ConversionOptions, ConversionOrchestrator, ConversionPlan, build_conversion_plan,
    with_pause_controller,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tracing::{error, info};

/// Расширенное описание элемента файла в очереди конвертации.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFileEntry {
    /// Абсолютный путь к файлу.
    pub path: String,
    /// Имя файла.
    pub name: String,
    /// Размер файла в байтах.
    pub size_bytes: u64,
    /// Отформатированный размер (`МБ`/`ГБ`).
    pub size_formatted: String,
    /// Категория (`Video`, `Audio`, `Document`, `Image`).
    pub category: crate::FileCategory,
}

/// Строит план конвертации на основе списка файлов и настроек из интерфейса.
#[tauri::command]
pub fn build_conversion_plan_cmd(files: Vec<String>, options: ConversionOptions) -> ConversionPlan {
    let paths: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
    build_conversion_plan(&paths, &options)
}

/// Запускает пакетную конвертацию и транслирует прогресс в событие `melcora://conversion-progress`.
#[tauri::command]
pub async fn start_conversion_cmd(
    app: AppHandle,
    window: tauri::WebviewWindow,
    operation_id: String,
    state: State<'_, AppState>,
    files: Vec<String>,
    options: ConversionOptions,
) -> Result<Vec<ConversionResult>, String> {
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

        info!(
            "Запуск пакетной конвертации (заданий: {})",
            plan.total_jobs()
        );

        let app_for_progress = app.clone();
        let window_label = window.label().to_owned();
        let cb: crate::ProgressCallback<crate::ConversionProgress> = Arc::new(move |report| {
            let _ =
                app_for_progress.emit_to(&window_label, "melcora://conversion-progress", report);
        });

        let result =
            with_pause_controller(pause, orchestrator.execute_plan(&plan, cb, token)).await;
        drop(operation);

        match result {
            Ok(list) => Ok(list),
            Err(err) => {
                error!("Ошибка пакетной конвертации: {err}");
                Err(err.to_string())
            }
        }
    })
    .await
}
