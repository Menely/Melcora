//! Tauri commands for window management: detaching tabs (`ToolWindow`),
//! reattaching them, opening `MediaInfoWindow`, and custom window frame buttons.

use crate::state::AppState;
use crate::window::{open_detached_tool_window, open_media_info_window, reveal_prepared_window};
use tauri::{AppHandle, Emitter, Manager, State};

/// Detaches a tool tab into a standalone `ToolWindow`.
#[tauri::command]
pub fn open_detached_tool_window_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    tag: String,
    title: String,
) -> Result<String, String> {
    open_detached_tool_window(&app, &state, &tag, &title)
}

/// Reattaches a detached tab back to the main window and closes the child window.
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

/// Opens the detailed media inspection window `MediaInfoWindow`.
#[tauri::command]
pub fn open_media_info_window_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<String, String> {
    open_media_info_window(&app, &state, &file_path)
}

/// Removes DWM cloaking and reveals the window once WebView2 UI is ready,
/// immediately activating the system backdrop material (Acrylic/Mica) without initial transparency.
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

/// Minimizes the specified window.
#[tauri::command]
pub fn window_minimize_cmd(app: AppHandle, window_label: String) {
    if let Some(win) = app.get_webview_window(&window_label) {
        let _ = win.minimize();
    }
}

/// Toggles maximize/restore on the specified window.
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

/// Closes the specified window.
#[tauri::command]
pub fn window_close_cmd(app: AppHandle, window_label: String) {
    if let Some(win) = app.get_webview_window(&window_label) {
        let _ = win.close();
    }
}
