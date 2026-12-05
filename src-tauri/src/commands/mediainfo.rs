//! Независимые отчёты ffprobe и библиотеки MediaInfo.
use crate::{MediaInfoDetails, ProcessRequest, ProcessRunner, state::AppState};
use std::{path::PathBuf, time::Duration};
use tauri::State;

/// Возвращает технический отчёт ffprobe без ожидания дополнительного анализа.
#[tauri::command]
pub async fn analyze_media_info_cmd(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<MediaInfoDetails, String> {
    crate::with_tool_log_context("MediaInfo", async move {
        let operation = state
            .operations
            .try_register_operation(&format!("mediainfo:{}", uuid::Uuid::new_v4()))?;
        state
            .media_probe
            .analyze(&PathBuf::from(&file_path), operation.token())
            .await
            .map_err(|error| {
                tracing::error!(%error, "Ошибка анализа ffprobe");
                error.to_string()
            })
    })
    .await
}

/// Получает текст MediaInfo в изолированном дочернем процессе с таймаутом и отменой.
#[tauri::command]
pub async fn analyze_native_media_info_cmd(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<String, String> {
    crate::with_tool_log_context("MediaInfo", async move {
        let operation = state.operations.try_register_operation(&format!("mediainfo:{}", uuid::Uuid::new_v4()))?;
        let tools = state.tool_locator.tools_root().map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| state.app_paths.data_directory().join("tools"));
        #[cfg(windows)]
        let library = tools.join("mediainfo").join("MediaInfo.dll");
        #[cfg(target_os = "linux")]
        let library = tools.join("mediainfo").join("libmediainfo.so.0");
        #[cfg(target_os = "macos")]
        let library = tools.join("mediainfo").join("libmediainfo.0.dylib");
        // Установленные через настройки пакеты имеют приоритет над read-only комплектом.
        let installed_library = state.app_paths.data_directory().join("tools").join("mediainfo")
            .join(library.file_name().ok_or("Не удалось определить имя библиотеки MediaInfo")?);
        let library = if tokio::fs::try_exists(&installed_library).await.map_err(|error| error.to_string())? {
            installed_library
        } else { library };
        let path = std::path::absolute(file_path).map_err(|e| e.to_string())?;
        let mut request = ProcessRequest::new(std::env::current_exe().map_err(|e| e.to_string())?, vec![
            "--melcora-mediainfo-helper".to_owned(), library.to_string_lossy().into_owned(), path.to_string_lossy().into_owned(),
        ]);
        request.timeout = Some(Duration::from_secs(120));
        let output = state.process_runner.run_structured(request, operation.token()).await.map_err(|error| {
            tracing::warn!(%error, "Не удалось получить отчёт MediaInfo"); error.to_string()
        })?;
        if !output.is_success() || output.standard_output.trim().is_empty() {
            tracing::warn!(stderr=%output.standard_error, "Дочерний анализатор MediaInfo завершился с ошибкой");
            return Err(format!("MediaInfo недоступен: {}", output.standard_error));
        }
        Ok(output.standard_output)
    }).await
}
