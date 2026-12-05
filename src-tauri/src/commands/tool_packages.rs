//! Тонкие команды настройки и установки внешних инструментов.
use crate::state::AppState;
use crate::tools::packages::{ToolPackageProgress, ToolPackagesCatalog};
use std::sync::Arc;
use tauri::{Emitter, Manager, State, WebviewWindow};
use tracing::warn;

/// Возвращает опубликованные пакеты и обнаруженную локальную установку.
#[tauri::command]
pub async fn get_tool_packages_cmd(
    state: State<'_, AppState>,
) -> Result<ToolPackagesCatalog, String> {
    Ok(state.tool_packages.catalog().await)
}
/// Устанавливает инструмент, исключая одновременно выполняющиеся рабочие операции.
#[tauri::command]
pub async fn install_tool_package_cmd(
    state: State<'_, AppState>,
    window: WebviewWindow,
    id: String,
    operation_id: String,
) -> Result<(), String> {
    let operation_id = uuid::Uuid::parse_str(&operation_id)
        .map_err(|error| format!("Некорректный идентификатор установки: {error}"))?;
    let lease = state
        .operations
        .reserve_tool_install(window.label(), operation_id)?;
    let manager = state.tool_packages.clone();
    let locator = state.tool_locator.clone();
    let runner = state.process_runner.clone();
    // Отвязанный worker владеет lease и staging до завершения даже при закрытии окна.
    // Отмена IPC-future не должна освобождать инструменты посреди распаковки/фиксации.
    tauri::async_runtime::spawn(async move {
        let events = window.clone();
        let progress = Arc::new(move |mut progress: ToolPackageProgress| {
            progress.operation_id = operation_id.to_string();
            if let Err(error) = events.emit("melcora://tool-package-progress", progress) {
                warn!(%error, "Не удалось отправить прогресс установки инструмента");
            }
        });
        let result = manager
            .install(&id, lease.token(), progress, &locator, runner.as_ref())
            .await;
        if let Err(error) = &result {
            warn!(id, %error, "Не удалось установить инструмент");
        }
        drop(lease);
        if let Err(error) = window
            .app_handle()
            .emit("melcora://tool-packages-changed", ())
        {
            warn!(%error, "Не удалось сообщить об изменении пакетов инструментов");
        }
        result
    })
    .await
    .map_err(|error| format!("Сбой задачи установки инструмента: {error}"))?
}
/// Отменяет загрузку пакета до начала атомарной фиксации.
#[tauri::command]
pub async fn cancel_tool_package_cmd(
    state: State<'_, AppState>,
    window: WebviewWindow,
    operation_id: String,
) -> Result<bool, String> {
    let operation_id = uuid::Uuid::parse_str(&operation_id)
        .map_err(|error| format!("Некорректный идентификатор установки: {error}"))?;
    Ok(state.operations.cancel_operation(&format!(
        "__tool_install__:{}:{operation_id}",
        window.label()
    )))
}
