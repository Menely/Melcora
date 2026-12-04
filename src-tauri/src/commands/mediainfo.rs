//! Tauri-команда окна `MediaInfoWindow` для глубокого анализа медиафайла.

use crate::MediaInfoDetails;
use crate::state::AppState;
use std::path::PathBuf;
use tauri::State;
use tokio_util::sync::CancellationToken;
use tracing::error;

/// Анализирует медиафайл через `ffprobe` и возвращает структурированный отчёт и JSON.
#[tauri::command]
pub async fn analyze_media_info_cmd(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<MediaInfoDetails, String> {
    crate::with_tool_log_context("MediaInfo", async move {
        let path = PathBuf::from(&file_path);
        let token = CancellationToken::new();

        state
            .media_probe
            .analyze(&path, token)
            .await
            .map_err(|err| {
                error!("Ошибка анализа MediaInfo («{file_path}»): {err}");
                err.to_string()
            })
    })
    .await
}
