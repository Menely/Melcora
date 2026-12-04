//! Tauri-команды управления окнами: открепление вкладок (`ToolWindow`),
//! возврат обратно, открытие `MediaInfoWindow` и кастомные кнопки рамки окна.

use crate::state::AppState;
use crate::window::{open_detached_tool_window, open_media_info_window, reveal_prepared_window};
use tauri::{AppHandle, Emitter, Manager, State};

/// Открепляет вкладку инструмента в отдельное окно `ToolWindow`.
#[tauri::command]
pub fn open_detached_tool_window_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    tag: String,
    title: String,
) -> Result<String, String> {
    open_detached_tool_window(&app, &state, &tag, &title)
}

/// Возвращает откреплённую вкладку обратно в главное окно и закрывает дочернее окно.
#[tauri::command]
pub fn reattach_tool_window_cmd(
    app: AppHandle,
    window_label: String,
    tag: String,
) -> Result<(), String> {
    let _ = app.emit_to("main", "melcora://reattach-tab", tag);
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.set_focus();
    }
    if window_label != "main"
        && let Some(child) = app.get_webview_window(&window_label)
    {
        let _ = child.close();
    }
    Ok(())
}

/// Открывает окно подробного анализа медиафайла `MediaInfoWindow`.
#[tauri::command]
pub fn open_media_info_window_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<String, String> {
    open_media_info_window(&app, &state, &file_path)
}

/// Снимает DWM-маскировку и показывает окно после полной готовности интерфейса WebView2,
/// мгновенно активируя системный материал фона (Acrylic/Mica) без начальной прозрачности.
#[tauri::command]
pub fn window_show_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    window_label: String,
    reason: Option<String>,
) {
    if let Some(win) = app.get_webview_window(&window_label) {
        let source = reason.as_deref().unwrap_or("ui-ready");
        let _ = reveal_prepared_window(&win, Some(&state), source);
    }
}

/// Сворачивает указанное окно.
#[tauri::command]
pub fn window_minimize_cmd(app: AppHandle, window_label: String) {
    if let Some(win) = app.get_webview_window(&window_label) {
        let _ = win.minimize();
    }
}

/// Разворачивает или восстанавливает размер указанного окна.
#[tauri::command]
pub fn window_toggle_maximize_cmd(app: AppHandle, window_label: String) {
    if let Some(win) = app.get_webview_window(&window_label) {
        let is_max = win.is_maximized().unwrap_or(false);
        if is_max {
            let _ = win.unmaximize();
        } else {
            let _ = win.maximize();
        }
    }
}

/// Закрывает указанное окно.
#[tauri::command]
pub fn window_close_cmd(app: AppHandle, window_label: String) {
    if let Some(win) = app.get_webview_window(&window_label) {
        let _ = win.close();
    }
}
