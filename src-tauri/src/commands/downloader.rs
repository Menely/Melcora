//! Tauri-команды инструмента «Загрузчик» и хранилища пресетов авторизации.

use crate::state::AppState;
use crate::{AuthPreset, DownloadProgress, DownloadRequest, TaskbarProgressState, VideoMetadata};
use crate::{
    DownloadFlagsOptions, GroupedMediaFormats, audio_format_arg, build_download_flags,
    build_extra_flags, estimate_total_size_mb, format_download_progress, group_formats,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tracing::{error, info};

/// Результат анализа URL ролика со сгруппированными форматами.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzedDownloadPayload {
    /// Метаданные ролика (`title`, `channel`, `duration`, `thumbnail_url`).
    pub metadata: VideoMetadata,
    /// Сгруппированные и отсортированные форматы видео/аудио/субтитров.
    pub grouped: GroupedMediaFormats,
}

/// Запрос на скачивание медиаконтента из интерфейса.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadCommandRequest {
    /// Целевой URL видео или манифеста.
    pub url: String,
    /// Каталог сохранения.
    pub output_directory: String,
    /// Селектор формата для `yt-dlp` (`-f`).
    pub format_selector: String,
    /// Режим загрузки (`0` — видео+аудио, `1` — только аудио, `2` — видео+субтитры).
    pub download_type_index: i32,
    /// Индекс формата аудио для конвертации (`0` — mp3, `1` — m4a, `2` — flac).
    pub audio_format_index: i32,
    /// Расширение выбранного видеоформата (`mp4`, `webm`, `mkv`).
    pub video_extension: Option<String>,
    /// Код языка выбранных субтитров.
    pub subtitle_language: Option<String>,
    /// Автоматически сгенерированные субтитры или авторские.
    pub subtitle_is_auto: bool,
    /// Упаковать субтитры в контейнер MKV.
    pub pack_subs_into_mkv: bool,
    /// Встраивать метаданные и обложку в загруженный файл.
    pub embed_metadata: bool,
    /// Использовать ли авторизацию выбранным пресетом.
    pub is_auth_enabled: bool,
    /// Использовать ли cookies из браузера.
    pub use_browser_cookies: bool,
    /// Индекс выбранного браузера.
    pub selected_browser_index: i32,
}

/// Состояние хранилища пресетов авторизации для фронтенда.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStateDto {
    /// Список пресетов.
    pub presets: Vec<AuthPreset>,
    /// Индекс активного пресета (`-1` если не выбран).
    pub selected_index: i32,
}

/// Анализирует URL через `yt-dlp` и возвращает метаданные с готовыми группами форматов.
#[tauri::command]
pub async fn analyze_download_url_cmd(
    state: State<'_, AppState>,
    url: String,
    is_auth_enabled: bool,
    use_browser_cookies: bool,
    selected_browser_index: i32,
) -> Result<AnalyzedDownloadPayload, String> {
    crate::with_tool_log_context("Downloader", async move {
        let extra = build_extra_flags(
            state.app_paths.data_directory(),
            &state.auth_store,
            is_auth_enabled,
            use_browser_cookies,
            selected_browser_index,
        );
        let extra_opt = (!extra.is_empty()).then_some(extra);

        let token = state.begin_operation("downloader-analyze");
        let timeout_token = token.clone();
        let cancel_handle = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(35)).await;
            timeout_token.cancel();
        });

        info!("Анализ ссылки: {url}");
        let metadata_res = state
            .downloader
            .fetch_info(&url, extra_opt.as_deref(), token)
            .await;
        cancel_handle.abort();
        state.finish_operation("downloader-analyze");

        match metadata_res {
            Ok(metadata) => {
                info!(
                    "Получены форматы для «{}» (вариантов: {}, субтитров: {})",
                    metadata.title,
                    metadata.formats.len(),
                    metadata.subtitles.len()
                );
                let grouped = group_formats(&metadata);
                Ok(AnalyzedDownloadPayload { metadata, grouped })
            }
            Err(err) => {
                error!("Ошибка анализа ссылки ({url}): {err}");
                Err(err.to_string())
            }
        }
    })
    .await
}

/// Выполняет скачивание ролика через `yt-dlp` с трансляцией прогресса в UI и на панель задач.
#[tauri::command]
pub async fn start_download_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DownloadCommandRequest,
) -> Result<(), String> {
    crate::with_tool_log_context("Downloader", async move {
        let extra = build_download_flags(
            state.app_paths.data_directory(),
            &state.auth_store,
            &DownloadFlagsOptions {
                download_type_index: request.download_type_index,
                video_extension: request.video_extension.as_deref(),
                subtitle_language: request.subtitle_language.as_deref(),
                subtitle_is_auto: request.subtitle_is_auto,
                pack_subs_into_mkv: request.pack_subs_into_mkv,
                embed_metadata: request.embed_metadata,
                is_auth_enabled: request.is_auth_enabled,
                use_browser_cookies: request.use_browser_cookies,
                selected_browser_index: request.selected_browser_index,
            },
        );

        let audio_convert_format = if request.download_type_index == 1 {
            Some(audio_format_arg(request.audio_format_index).to_string())
        } else {
            None
        };

        let dl_req = DownloadRequest {
            url: request.url.clone(),
            output_directory: PathBuf::from(&request.output_directory),
            format_selector: request.format_selector,
            audio_convert_format,
            extra_flags: (!extra.is_empty()).then_some(extra),
        };

        let token = state.begin_operation("downloader");
        crate::TaskbarProgress::set_progress_state(
            state.taskbar.as_ref(),
            TaskbarProgressState::Normal,
        );

        info!("Старт загрузки: {}", request.url);

        let app_for_progress = app.clone();
        let taskbar_for_progress = Arc::clone(&state.taskbar);
        let cb: crate::ProgressCallback<DownloadProgress> = Arc::new(move |report| {
            crate::TaskbarProgress::set_progress_percent(
                taskbar_for_progress.as_ref(),
                report.percent,
            );
            let _ = app_for_progress.emit("melcora://download-progress", report);
        });

        let dl_category = match request.download_type_index {
            0 => "Video",
            1 => "Audio",
            2 => "Subtitles",
            _ => "Other",
        };

        let res = state.downloader.download(dl_req, cb, token).await;
        state.finish_operation("downloader");
        crate::TaskbarProgress::reset(state.taskbar.as_ref());

        match res {
            Ok(()) => {
                if let Err(err) = state.statistics.record_operation_batch(
                    crate::StatsOperationKind::Download,
                    1,
                    0,
                    0,
                    &[(dl_category, 1)],
                ) {
                    tracing::warn!("Не удалось обновить статистику загрузки: {err}");
                }
                Ok(())
            }
            Err(err) => {
                if !matches!(err, crate::MelcoraError::Cancelled)
                    && let Err(stat_err) = state.statistics.record_operation_batch(
                        crate::StatsOperationKind::Download,
                        0,
                        1,
                        0,
                        &[],
                    )
                {
                    tracing::warn!(
                        "Не удалось зафиксировать сбой загрузки в статистике: {stat_err}"
                    );
                }
                error!("Ошибка скачивания ({}): {err}", request.url);
                Err(err.to_string())
            }
        }
    })
    .await
}

/// Возвращает текущий список пресетов авторизации и индекс выбранного.
#[tauri::command]
pub fn get_auth_state_cmd(state: State<'_, AppState>) -> AuthStateDto {
    let (presets, selected_index) = state.auth_store.snapshot();
    AuthStateDto {
        presets,
        selected_index,
    }
}

/// Сохраняет обновлённый список пресетов авторизации в зашифрованное хранилище `auth_data.json`.
#[tauri::command]
pub fn save_auth_state_cmd(
    state: State<'_, AppState>,
    payload: AuthStateDto,
) -> Result<(), String> {
    state
        .auth_store
        .replace_all(payload.presets, payload.selected_index);
    state.auth_store.save().map_err(|err| {
        error!("Ошибка сохранения пресетов авторизации: {err}");
        err.to_string()
    })
}

/// Форматирует прогресс загрузки и оценивает общий объём в МБ.
#[tauri::command]
pub fn format_download_summary_cmd(
    percent: f64,
    total_size: String,
    video: Option<crate::VideoFormat>,
    audio: Option<crate::VideoFormat>,
) -> (String, f64) {
    (
        format_download_progress(percent, &total_size),
        estimate_total_size_mb(video.as_ref(), audio.as_ref()),
    )
}
