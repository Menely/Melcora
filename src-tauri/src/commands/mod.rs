//! Общие Tauri-команды оболочки: начальное состояние, настройки,
//! статистика, журнал событий и отмена фоновых операций.

pub mod converter;
pub mod downloader;
pub mod extractor;
pub mod mediainfo;
pub mod shell;
pub mod windows;

use crate::state::AppState;
use crate::window::{apply_appearance_to_all_windows, apply_window_appearance};
use crate::{
    AppSettings, StatisticsData, ToolCategoryInfo, ToolDefinition, all_tools, home_categories,
};
use crate::{LogEntry, ToolLocator};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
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
    }
}

/// Сохраняет обновлённые настройки в `settings.json` и применяет тему/фон ко всем окнам.
#[tauri::command]
pub fn save_settings_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(AppSettings, bool), String> {
    let main_win = app.get_webview_window("main");
    let updated = state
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
        .map_err(|err| err.to_string())?;

    let backdrop_active = apply_appearance_to_all_windows(
        &app,
        updated.selected_theme_index,
        updated.selected_backdrop_index,
    );
    Ok((updated, backdrop_active))
}

/// Немедленно применяет предпросмотр темы и эффекта фона ко всем открытым окнам.
#[tauri::command]
pub fn apply_appearance_cmd(app: AppHandle, theme_index: i32, backdrop_index: i32) -> bool {
    apply_appearance_to_all_windows(&app, theme_index, backdrop_index)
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
pub fn pause_operation_cmd(state: State<'_, AppState>, key: String) -> bool {
    use crate::tools::{TaskbarProgress, TaskbarProgressState};

    let paused = state.pause_operation(&key);
    if paused {
        if key == "converter" {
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
pub fn resume_operation_cmd(state: State<'_, AppState>, key: String) -> bool {
    use crate::tools::{TaskbarProgress, TaskbarProgressState};

    let resumed = state.resume_operation(&key);
    if resumed {
        if key == "converter" {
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
pub fn cancel_operation_cmd(state: State<'_, AppState>, key: String) -> bool {
    let cancelled = state.cancel_operation(&key);
    if cancelled {
        info!(operation = %key, "Запрошена отмена операции пользователем");
    }
    cancelled
}
