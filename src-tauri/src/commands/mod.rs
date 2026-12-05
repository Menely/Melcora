//! Общие Tauri-команды оболочки: начальное состояние, настройки,
//! статистика, журнал событий и отмена фоновых операций.

pub mod converter;
pub mod downloader;
pub mod extractor;
pub mod mediainfo;
pub mod shell;
pub mod tool_packages;
pub mod windows;

use crate::portable::storage::{StorageReport, build_storage_report};
use crate::portable::{
    load_portable_backdrop_data_url, remove_portable_backdrop_images, store_portable_backdrop_image,
};
use crate::state::AppState;
use crate::window::{apply_appearance_to_all_windows, apply_window_appearance};
use crate::{
    AppSettings, StatisticsData, ToolCategoryInfo, ToolDefinition, all_tools, home_categories,
};
use crate::{LogEntry, ToolLocator};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tracing::{info, warn};

/// Начальный снимок состояния приложения при запуске окна UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapState {
    /// Текущие настройки.
    pub settings: AppSettings,
    /// Статистика запусков и обработанных файлов.
    pub statistics: StatisticsData,
    /// Полный список инструментов (активные и заглушки).
    pub tools: Vec<ToolDefinition>,
    /// Группировка инструментов для главной витрины.
    pub categories: Vec<ToolCategoryInfo>,
    /// Доступность `qaac64` на текущей ОС.
    pub has_qaac: bool,
    /// Признак запущенной ОС (`windows`, `macos`, `linux`).
    pub os_family: &'static str,
    /// Активен ли системный эффект прозрачности фона окна.
    pub backdrop_active: bool,
    /// Версия приложения из манифеста.
    pub app_version: &'static str,
    /// Путь к каталогу временных файлов.
    pub temp_dir: String,
    /// Путь к каталогу журналов.
    pub logs_dir: String,
    /// Фактические каталоги и границы переносимости текущего запуска.
    pub storage: StorageReport,
}

/// Возвращает полный начальный пакет данных для инициализации оболочки UI.
#[tauri::command]
pub fn get_bootstrap_state_cmd(app: AppHandle, state: State<'_, AppState>) -> BootstrapState {
    let settings = state.settings.snapshot();
    let backdrop_active = app.get_webview_window("main").is_some_and(|win| {
        apply_window_appearance(
            &win,
            settings.selected_theme_index,
            settings.selected_backdrop_index,
            settings.backdrop_intensity,
        )
    });

    BootstrapState {
        settings,
        statistics: state.statistics.snapshot(),
        tools: all_tools().to_vec(),
        categories: home_categories(),
        has_qaac: state.tool_locator.has_qaac(),
        os_family: std::env::consts::OS,
        backdrop_active,
        app_version: crate::app_version(),
        temp_dir: state.app_paths.temp_directory().display().to_string(),
        logs_dir: state.paths.logs_directory().display().to_string(),
        storage: build_storage_report(&state.paths, state.tool_locator.tools_root(), &app),
    }
}

/// Сохраняет обновлённые настройки в `settings.json` и применяет тему/фон ко всем окнам.
#[tauri::command]
pub fn save_settings_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
    base_settings: Option<AppSettings>,
) -> Result<(AppSettings, bool), String> {
    let main_win = app.get_webview_window("main");
    let mut settings = settings;
    if settings.remember_window_size {
        let current = state.settings.snapshot();
        if current.remember_window_size {
            settings.window_width = current.window_width;
            settings.window_height = current.window_height;
            settings.window_x = current.window_x;
            settings.window_y = current.window_y;
        } else if let Some(window) = main_win.as_ref() {
            let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
            if let Ok(size) = window.inner_size() {
                settings.window_width = (f64::from(size.width) / scale).round() as i32;
                settings.window_height = (f64::from(size.height) / scale).round() as i32;
            }
            if let Ok(position) = window.outer_position() {
                settings.window_x = (f64::from(position.x) / scale).round() as i32;
                settings.window_y = (f64::from(position.y) / scale).round() as i32;
            }
        }
    }
    let updated = if let Some(base) = base_settings {
        state
            .settings
            .merge_snapshot(&base, &settings)
            .map_err(|err| err.to_string())?
    } else {
        state
            .settings
            .update(|cfg| {
                let (prev_w, prev_h, prev_x, prev_y) = (
                    cfg.window_width,
                    cfg.window_height,
                    cfg.window_x,
                    cfg.window_y,
                );
                *cfg = settings;
                if cfg.remember_window_size {
                    if prev_w > 0 && prev_h > 0 {
                        cfg.window_width = prev_w;
                        cfg.window_height = prev_h;
                    } else if let Some(win) = main_win.as_ref() {
                        let scale = win.scale_factor().unwrap_or(1.0).max(1.0);
                        if let Ok(size) = win.inner_size() {
                            let w = (f64::from(size.width) / scale).round() as i32;
                            let h = (f64::from(size.height) / scale).round() as i32;
                            if w >= 720 && h >= 480 {
                                cfg.window_width = w;
                                cfg.window_height = h;
                            }
                        }
                        if let Ok(pos) = win.outer_position() {
                            let x = (f64::from(pos.x) / scale).round() as i32;
                            let y = (f64::from(pos.y) / scale).round() as i32;
                            if (-10_000..=10_000).contains(&x)
                                && (-10_000..=10_000).contains(&y)
                                && !(x == -1 && y == -1)
                            {
                                cfg.window_x = x;
                                cfg.window_y = y;
                            }
                        }
                    }
                    if (-10_000..=10_000).contains(&prev_x)
                        && (-10_000..=10_000).contains(&prev_y)
                        && !(prev_x == -1 && prev_y == -1)
                    {
                        cfg.window_x = prev_x;
                        cfg.window_y = prev_y;
                    }
                }
            })
            .map_err(|err| err.to_string())?
    };

    let backdrop_active = apply_appearance_to_all_windows(
        &app,
        updated.selected_theme_index,
        updated.selected_backdrop_index,
        updated.backdrop_intensity,
    );
    if let Err(err) = app.emit("melcora://settings-changed", &updated) {
        warn!(error=%err,"Не удалось синхронизировать настройки окон");
    }
    Ok((updated, backdrop_active))
}

/// Немедленно применяет предпросмотр темы и эффекта фона ко всем открытым окнам.
#[tauri::command]
pub fn apply_appearance_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    theme_index: i32,
    backdrop_index: i32,
    backdrop_intensity: Option<i32>,
) -> bool {
    let intensity =
        backdrop_intensity.unwrap_or_else(|| state.settings.snapshot().backdrop_intensity);
    apply_appearance_to_all_windows(&app, theme_index, backdrop_index, intensity)
}

/// Возвращает накопленную историю записей журнала (до 1000 последних строк).
#[tauri::command]
pub fn get_logs_history_cmd(state: State<'_, AppState>) -> Vec<LogEntry> {
    state
        .log_history
        .lock()
        .map(|guard| guard.iter().cloned().collect())
        .unwrap_or_default()
}

/// Возвращает снимок статистики работы приложения.
#[tauri::command]
pub fn get_statistics_cmd(state: State<'_, AppState>) -> StatisticsData {
    state.statistics.snapshot()
}

/// Фиксирует запуск инструмента в статистике.
#[tauri::command]
pub fn register_tool_launch_cmd(state: State<'_, AppState>, tag: Option<String>) {
    if let Err(err) = state.statistics.register_tool_launch_for(tag.as_deref()) {
        warn!("Не удалось обновить счётчик запусков инструмента: {err}");
    }
}

/// Полностью сбрасывает накопленную статистику и возвращает обновлённый снимок.
#[tauri::command]
pub fn reset_statistics_cmd(state: State<'_, AppState>) -> Result<StatisticsData, String> {
    state.statistics.reset().map_err(|err| err.to_string())
}

/// Приостанавливает активную операцию и замораживает её дочерние процессы.
#[tauri::command]
pub fn pause_operation_cmd(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    key: String,
    operation_id: String,
) -> bool {
    let key = format!("{}::{key}:{operation_id}", window.label());
    use crate::tools::{TaskbarProgress, TaskbarProgressState};

    let paused = state.operations.pause_operation(&key);
    if paused {
        if key.contains("::converter:") {
            state
                .taskbar
                .set_progress_state(TaskbarProgressState::Paused);
        }
        info!(operation = %key, "Операция поставлена на паузу");
    }
    paused
}

/// Возобновляет приостановленную операцию и её дочерние процессы.
#[tauri::command]
pub fn resume_operation_cmd(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    key: String,
    operation_id: String,
) -> bool {
    let key = format!("{}::{key}:{operation_id}", window.label());
    use crate::tools::{TaskbarProgress, TaskbarProgressState};

    let resumed = state.operations.resume_operation(&key);
    if resumed {
        if key.contains("::converter:") {
            state
                .taskbar
                .set_progress_state(TaskbarProgressState::Normal);
        }
        info!(operation = %key, "Операция снята с паузы");
    }
    resumed
}

/// Отменяет активную операцию по ключу (`"converter"`, `"extractor"`, `"downloader"`).
#[tauri::command]
pub fn cancel_operation_cmd(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    key: String,
    operation_id: String,
) -> bool {
    let key = format!("{}::{key}:{operation_id}", window.label());
    let cancelled = state.operations.cancel_operation(&key);
    if cancelled {
        info!(operation = %key, "Запрошена отмена операции пользователем");
    }
    cancelled
}

/// Сохраняет выбранный файл как портативное фоновое изображение и возвращает `(AppSettings, data_url)`.
#[tauri::command]
pub async fn set_backdrop_image_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    source_path: String,
) -> Result<(AppSettings, String), String> {
    let app_paths = Arc::clone(&state.app_paths);
    let src = PathBuf::from(&source_path);
    let (stored_name, data_url) = tokio::task::spawn_blocking(move || {
        store_portable_backdrop_image(app_paths.as_ref(), &src)
    })
    .await
    .map_err(|err| format!("Ошибка фонового сохранения обоев: {err}"))?
    .map_err(|err| err.to_string())?;

    let updated = state
        .settings
        .update(|cfg| {
            cfg.backdrop_image_path = stored_name.clone();
        })
        .map_err(|err| err.to_string())?;

    let _ = app.emit("melcora://backdrop-image-changed", ());
    info!(file = %stored_name, "Установлено пользовательское фоновое изображение");
    Ok((updated, data_url))
}

/// Загружает сохранённое портативное фоновое изображение в виде `data:` URL.
#[tauri::command]
pub async fn get_backdrop_image_data_cmd(
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let stored_ref = state.settings.snapshot().backdrop_image_path;
    if stored_ref.trim().is_empty() {
        return Ok(None);
    }
    let app_paths = Arc::clone(&state.app_paths);
    tokio::task::spawn_blocking(move || {
        load_portable_backdrop_data_url(app_paths.as_ref(), &stored_ref)
    })
    .await
    .map_err(|err| format!("Ошибка чтения фонового изображения: {err}"))?
    .map_err(|err| err.to_string())
}

/// Удаляет портативное фоновое изображение и сбрасывает путь в настройках.
#[tauri::command]
pub async fn clear_backdrop_image_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let app_paths = Arc::clone(&state.app_paths);
    tokio::task::spawn_blocking(move || remove_portable_backdrop_images(app_paths.as_ref()))
        .await
        .map_err(|err| format!("Ошибка удаления фонового изображения: {err}"))?;

    let updated = state
        .settings
        .update(|cfg| {
            cfg.backdrop_image_path.clear();
        })
        .map_err(|err| err.to_string())?;

    let _ = app.emit("melcora://backdrop-image-changed", ());
    info!("Пользовательское фоновое изображение удалено");
    Ok(updated)
}
