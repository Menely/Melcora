//! Управление главным окном, дочерними окнами инструментов (`ToolWindow`),
//! окном подробного анализа (`MediaInfoWindow`), системным фоном (`window-vibrancy`)
//! и переносимым профилем WebView2 в `temp/webview/`.

use crate::AppPaths;
use crate::state::AppState;
use serde::Serialize;
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, PhysicalPosition, PhysicalSize, Theme, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent, window::Color,
};
use tracing::{debug, info, warn};

const DEFAULT_WIDTH: f64 = 1200.0;
const DEFAULT_HEIGHT: f64 = 805.0;
const MIN_WIDTH: f64 = 850.0;
const MIN_HEIGHT: f64 = 550.0;

#[derive(Clone, Copy)]
struct AppliedAppearanceState {
    theme_index: i32,
    backdrop_index: i32,
    backdrop_intensity: i32,
    is_dark: bool,
    backdrop_active: bool,
}

static WINDOW_COUNTER: AtomicU64 = AtomicU64::new(1);
static APPEARANCE_CACHE: OnceLock<Mutex<HashMap<String, AppliedAppearanceState>>> = OnceLock::new();
static CLOAKED_WINDOWS: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
#[cfg(target_os = "linux")]
static LINUX_TRANSPARENT_WINDOWS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// Полезная нагрузка события перетаскивания файлов на окно ОС.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeFileDropPayload {
    /// Метка окна-приёмника (`main`, `tool-*` и т.д.).
    pub window_label: String,
    /// Список путей, переданных системой при сбросе файлов/папок.
    pub paths: Vec<String>,
}

/// Создаёт главное окно с размером по умолчанию (или сохранённой геометрией,
/// если включено `remember_window_size`), переносимым кэшем WebView и нативным Drag&Drop.
pub fn create_main_window(app: &AppHandle, state: &AppState) -> Result<WebviewWindow, String> {
    let settings = state.settings.snapshot();
    let (width, height, position) = resolve_main_window_geometry(&settings);
    let webview_dir = state.paths.temp_directory().join("webview");
    let (use_transparent, initial_bg) = resolve_window_surface("main", &settings);

    let mut builder =
        WebviewWindowBuilder::new(app, "main", WebviewUrl::App(PathBuf::from("index.html")))
            .title(&settings.app_name)
            .inner_size(width, height)
            .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
            .decorations(false)
            .transparent(use_transparent)
            .background_color(initial_bg)
            .visible(false)
            .data_directory(webview_dir);

    if let Some((pos_x, pos_y)) = position {
        builder = builder.position(pos_x, pos_y);
    } else {
        builder = builder.center();
    }

    let window = builder
        .build()
        .map_err(|err| format!("Не удалось создать главное окно: {err}"))?;

    attach_windows_taskbar(&window, state);
    cloak_and_prime_webview(&window);
    let _ = apply_window_appearance(
        &window,
        settings.selected_theme_index,
        settings.selected_backdrop_index,
        settings.backdrop_intensity,
    );
    attach_window_handlers(&window, app.clone(), true);
    schedule_visibility_fallback(&window, app.clone());

    info!(
        width,
        height,
        url = %window.url().map(|u| u.to_string()).unwrap_or_default(),
        "Главное окно Melcora создано"
    );
    Ok(window)
}

/// Открывает отдельное окно инструмента (`ToolWindow`) с возможностью возврата вкладки обратно.
pub fn open_detached_tool_window(
    app: &AppHandle,
    state: &AppState,
    tag: &str,
    title: &str,
) -> Result<String, String> {
    let prefix = format!("tool-{tag}-");
    if let Some((label, existing)) = app
        .webview_windows()
        .into_iter()
        .find(|(label, _)| label.starts_with(&prefix))
    {
        existing.set_focus().map_err(|err| err.to_string())?;
        return Ok(label);
    }
    let seq = WINDOW_COUNTER.fetch_add(1, Ordering::Relaxed);
    let label = format!("tool-{tag}-{seq}");
    let settings = state.settings.snapshot();
    let webview_dir = state.paths.temp_directory().join("webview");
    let target_url = format!("index.html?detached={}", encode_uri_component(tag));
    let (use_transparent, initial_bg) = resolve_window_surface(&label, &settings);

    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(PathBuf::from(target_url)))
        .title(format!("{title} — {}", settings.app_name))
        .inner_size(1060.0, 740.0)
        .min_inner_size(720.0, 480.0)
        .decorations(false)
        .transparent(use_transparent)
        .background_color(initial_bg)
        .visible(false)
        .center()
        .data_directory(webview_dir)
        .build()
        .map_err(|err| format!("Не удалось открыть отдельное окно инструмента: {err}"))?;

    cloak_and_prime_webview(&window);
    apply_window_appearance(
        &window,
        settings.selected_theme_index,
        settings.selected_backdrop_index,
        settings.backdrop_intensity,
    );
    attach_window_handlers(&window, app.clone(), false);
    schedule_visibility_fallback(&window, app.clone());

    Ok(label)
}

/// Открывает отдельное окно подробного анализа медиафайла (`MediaInfoWindow`).
pub fn open_media_info_window(
    app: &AppHandle,
    state: &AppState,
    file_path: &str,
) -> Result<String, String> {
    let seq = WINDOW_COUNTER.fetch_add(1, Ordering::Relaxed);
    let label = format!("mediainfo-{seq}");
    let settings = state.settings.snapshot();
    let webview_dir = state.paths.temp_directory().join("webview");
    let target_url = format!("index.html?mediainfo={}", encode_uri_component(file_path));
    let (use_transparent, initial_bg) = resolve_window_surface(&label, &settings);

    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(PathBuf::from(target_url)))
        .title(format!("MediaInfo — {}", settings.app_name))
        .inner_size(940.0, 680.0)
        .min_inner_size(680.0, 480.0)
        .decorations(false)
        .transparent(use_transparent)
        .background_color(initial_bg)
        .visible(false)
        .center()
        .data_directory(webview_dir)
        .build()
        .map_err(|err| format!("Не удалось открыть окно MediaInfo: {err}"))?;

    cloak_and_prime_webview(&window);
    apply_window_appearance(
        &window,
        settings.selected_theme_index,
        settings.selected_backdrop_index,
        settings.backdrop_intensity,
    );
    attach_window_handlers(&window, app.clone(), false);
    schedule_visibility_fallback(&window, app.clone());

    Ok(label)
}

/// Маскирует окно на уровне DWM (`DWMWA_CLOAK`) и переводит `HWND` в состояние `WS_VISIBLE`,
/// чтобы движок WebView2 заранее отрисовал GPU-кадр в фоне без прозрачной или белой вспышки.
fn cloak_and_prime_webview(window: &WebviewWindow) {
    let created_at = Instant::now();
    set_window_transitions_disabled(window, true);
    if set_window_cloak(window, true) {
        let map = CLOAKED_WINDOWS.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = map.lock() {
            guard.insert(window.label().to_owned(), created_at);
        }
        let _ = window.show();
    }
}

/// Снимает DWM-маскировку и показывает окно в одном кадре с уже активным системным фоном
/// (Acrylic/Vibrancy) и готовым содержимым WebView2.
pub fn reveal_prepared_window(
    window: &WebviewWindow,
    state: Option<&AppState>,
    reason: &str,
) -> bool {
    let label = window.label().to_owned();
    let cloaked_since = CLOAKED_WINDOWS
        .get()
        .and_then(|m| m.lock().ok().and_then(|mut g| g.remove(&label)));
    let was_hidden = matches!(window.is_visible(), Ok(false));

    if cloaked_since.is_none() && !was_hidden {
        let _ = window.set_focus();
        return false;
    }

    set_window_transitions_disabled(window, true);
    if was_hidden {
        let _ = window.show();
    }
    let _ = set_window_cloak(window, false);
    let _ = window.set_focus();

    if let Some(app_state) = state {
        let settings = app_state.settings.snapshot();
        let _ = reapply_window_appearance(
            window,
            settings.selected_theme_index,
            settings.selected_backdrop_index,
            settings.backdrop_intensity,
        );
    }

    let win_for_transitions = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        set_window_transitions_disabled(&win_for_transitions, false);
    });

    let elapsed_ms = cloaked_since.map_or(0, |started| started.elapsed().as_millis());
    debug!(
        window = %label,
        elapsed_ms,
        reason,
        was_cloaked = cloaked_since.is_some(),
        "Окно показано после готовности кадра WebView и материала DWM"
    );
    true
}

fn schedule_visibility_fallback(window: &WebviewWindow, app_handle: AppHandle) {
    let win_clone = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        let state_guard = app_handle.try_state::<AppState>();
        if reveal_prepared_window(&win_clone, state_guard.as_deref(), "fallback-1500ms") {
            warn!(
                window = %win_clone.label(),
                "Сработал резервный таймер показа окна (1500 мс)"
            );
        }
    });
}

/// Применяет тему (`0` — Светлая, `1` — Тёмная, `2` — Системная) и эффект фона (`0..=3`) ко всем окнам.
/// Возвращает `true`, если системный эффект прозрачности фактически применён.
pub fn apply_appearance_to_all_windows(
    app: &AppHandle,
    theme_index: i32,
    backdrop_index: i32,
    backdrop_intensity: i32,
) -> bool {
    let mut main_active = false;
    for (label, window) in app.webview_windows() {
        let applied =
            apply_window_appearance(&window, theme_index, backdrop_index, backdrop_intensity);
        if label == "main" {
            main_active = applied;
        }
    }
    main_active
}

/// Принудительно переприменяет тему и системный материал фона в обход кэша
/// (используется сразу после `show()` на Windows для мгновенной активации Acrylic/Blur в DWM).
pub fn reapply_window_appearance(
    window: &WebviewWindow,
    theme_index: i32,
    backdrop_index: i32,
    backdrop_intensity: i32,
) -> bool {
    if let Some(cache) = APPEARANCE_CACHE.get()
        && let Ok(mut guard) = cache.lock()
    {
        guard.remove(window.label());
    }
    #[cfg(target_os = "windows")]
    if backdrop_index == 4 {
        let _ = window_vibrancy::clear_blur(window);
    } else if backdrop_index != 3 {
        // Сбрасываем политику акцента перед повторным применением на размаскированном HWND,
        // чтобы Win32 гарантированно отправил свежий пакет размытия Acrylic в DWM.
        let _ = window_vibrancy::clear_acrylic(window);
    }
    apply_window_appearance(window, theme_index, backdrop_index, backdrop_intensity)
}

/// Применяет выбранную тему и системный материал фона через `window-vibrancy` к конкретному окну.
/// Возвращает `true`, если системный эффект прозрачности применён; `false` означает сплошной фон.
pub fn apply_window_appearance(
    window: &WebviewWindow,
    theme_index: i32,
    backdrop_index: i32,
    backdrop_intensity: i32,
) -> bool {
    let clamped_intensity = backdrop_intensity.clamp(10, 95);
    let target_theme = match theme_index {
        0 => Some(Theme::Light),
        1 => Some(Theme::Dark),
        _ => None,
    };

    if let Err(err) = window.set_theme(target_theme) {
        warn!("Не удалось применить тему окна: {err}");
    }

    let is_dark = match target_theme {
        Some(Theme::Dark) => true,
        Some(Theme::Light) => false,
        _ => matches!(window.theme(), Ok(Theme::Dark)),
    };

    let label = window.label().to_owned();
    let cache = APPEARANCE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut prev_backdrop = None;
    if let Ok(guard) = cache.lock()
        && let Some(&cached) = guard.get(&label)
    {
        if cached.theme_index == theme_index
            && cached.backdrop_index == backdrop_index
            && cached.backdrop_intensity == clamped_intensity
            && cached.is_dark == is_dark
        {
            return cached.backdrop_active;
        }
        prev_backdrop = Some(cached.backdrop_index);
    }

    let active = apply_backdrop_effect(
        window,
        backdrop_index,
        prev_backdrop,
        clamped_intensity,
        is_dark,
    );
    if let Ok(mut guard) = cache.lock() {
        guard.insert(
            label,
            AppliedAppearanceState {
                theme_index,
                backdrop_index,
                backdrop_intensity: clamped_intensity,
                is_dark,
                backdrop_active: active,
            },
        );
    }
    active
}

#[cfg(target_os = "windows")]
fn apply_backdrop_effect(
    window: &WebviewWindow,
    backdrop_index: i32,
    prev_backdrop: Option<i32>,
    backdrop_intensity: i32,
    is_dark: bool,
) -> bool {
    let clear_existing = || {
        let _ = window_vibrancy::clear_blur(window);
        let _ = window_vibrancy::clear_acrylic(window);
    };

    match prev_backdrop {
        Some(4) if backdrop_index != 4 => {
            let _ = window_vibrancy::clear_blur(window);
        }
        Some(prev) if prev != 3 && prev != 4 && (backdrop_index == 3 || backdrop_index == 4) => {
            let _ = window_vibrancy::clear_acrylic(window);
        }
        None => clear_existing(),
        _ => {}
    }

    if backdrop_index == 3 {
        return false;
    }

    let intensity = backdrop_intensity.clamp(10, 95);
    if backdrop_index == 4 {
        let blur_alpha = ((intensity * 140) / 100).clamp(14, 140) as u8;
        let blur_tint = if is_dark {
            (18, 20, 26, blur_alpha)
        } else {
            (246, 248, 252, blur_alpha)
        };
        return match window_vibrancy::apply_blur(window, Some(blur_tint)) {
            Ok(()) => true,
            Err(err) => {
                warn!(
                    backdrop_index,
                    "Не удалось применить системный эффект Glass Blur: {err}"
                );
                false
            }
        };
    }

    // Для Acrylic на Win10 передаётся настраиваемая альфа тинта, на Win11 интенсивность также регулируется CSS-слоем.
    let acrylic_alpha = ((intensity * 96) / 100).clamp(10, 115) as u8;
    let acrylic_tint = if is_dark {
        (18, 20, 26, acrylic_alpha)
    } else {
        (246, 248, 252, acrylic_alpha.saturating_add(12))
    };

    match window_vibrancy::apply_acrylic(window, Some(acrylic_tint)) {
        Ok(()) => true,
        Err(err) => {
            warn!(
                backdrop_index,
                "Не удалось применить системный эффект Acrylic: {err}"
            );
            false
        }
    }
}

#[cfg(target_os = "macos")]
fn apply_backdrop_effect(
    window: &WebviewWindow,
    backdrop_index: i32,
    _prev_backdrop: Option<i32>,
    _backdrop_intensity: i32,
    is_dark: bool,
) -> bool {
    use window_vibrancy::{LiquidGlassOptions, NSGlassEffectViewStyle, NSVisualEffectMaterial};

    let _ = window_vibrancy::clear_liquid_glass(window);
    let _ = window_vibrancy::clear_vibrancy(window);

    if backdrop_index == 6 {
        let _ = window.set_background_color(Some(Color(0, 0, 0, 0)));
        if window_vibrancy::apply_liquid_glass(
            window,
            LiquidGlassOptions::new(NSGlassEffectViewStyle::Regular),
        )
        .is_ok()
        {
            return true;
        }
        return match window_vibrancy::apply_vibrancy(
            window,
            NSVisualEffectMaterial::ContentBackground,
            None,
            None,
        ) {
            Ok(()) => true,
            Err(err) => {
                warn!(
                    backdrop_index,
                    "Не удалось применить Liquid Glass/ContentBackground: {err}"
                );
                let _ = window.set_background_color(Some(solid_color(is_dark)));
                false
            }
        };
    }

    let material = match backdrop_index {
        0 => NSVisualEffectMaterial::UnderWindowBackground,
        1 => NSVisualEffectMaterial::Sidebar,
        2 => NSVisualEffectMaterial::HudWindow,
        4 => NSVisualEffectMaterial::Popover,
        5 => NSVisualEffectMaterial::FullScreenUI,
        _ => {
            let _ = window.set_background_color(Some(solid_color(is_dark)));
            return false;
        }
    };
    let _ = window.set_background_color(Some(Color(0, 0, 0, 0)));
    match window_vibrancy::apply_vibrancy(window, material, None, None) {
        Ok(()) => true,
        Err(err) => {
            warn!(
                backdrop_index,
                "Не удалось применить эффект NSVisualEffectView: {err}"
            );
            let _ = window.set_background_color(Some(solid_color(is_dark)));
            false
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn apply_backdrop_effect(
    window: &WebviewWindow,
    backdrop_index: i32,
    _prev_backdrop: Option<i32>,
    _backdrop_intensity: i32,
    is_dark: bool,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        let label = window.label();
        let has_alpha_surface = LINUX_TRANSPARENT_WINDOWS
            .get()
            .and_then(|store| store.lock().ok())
            .is_some_and(|guard| guard.contains(label));

        if backdrop_index == 2 && has_alpha_surface {
            let _ = window.set_background_color(Some(Color(0, 0, 0, 0)));
            return true;
        }
    }

    #[cfg(not(target_os = "linux"))]
    let _ = backdrop_index;

    let _ = window.set_background_color(Some(solid_color(is_dark)));
    false
}

fn attach_window_handlers(window: &WebviewWindow, app_handle: AppHandle, persist_geometry: bool) {
    let label = window.label().to_string();
    window.on_window_event(move |event| match event {
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
            let path_strings: Vec<String> = paths
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect();
            if !path_strings.is_empty() {
                let payload = NativeFileDropPayload {
                    window_label: label.clone(),
                    paths: path_strings,
                };
                if let Err(err) = app_handle.emit("melcora://file-drop", payload) {
                    warn!("Ошибка отправки события сброса файлов в UI: {err}");
                }
            }
        }
        WindowEvent::Resized(size) if persist_geometry => {
            save_window_size(&app_handle, &label, *size);
        }
        WindowEvent::Moved(pos) if persist_geometry => {
            save_window_position(&app_handle, &label, *pos);
        }
        WindowEvent::CloseRequested { .. } => {
            if let Some(cache) = APPEARANCE_CACHE.get()
                && let Ok(mut guard) = cache.lock()
            {
                guard.remove(&label);
            }
            if let Some(cloaked) = CLOAKED_WINDOWS.get()
                && let Ok(mut guard) = cloaked.lock()
            {
                guard.remove(&label);
            }
            #[cfg(target_os = "linux")]
            if let Some(store) = LINUX_TRANSPARENT_WINDOWS.get()
                && let Ok(mut guard) = store.lock()
            {
                guard.remove(&label);
            }
            if label == "main" {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    if state.settings.snapshot().remember_window_size {
                        save_current_main_geometry(&app_handle);
                    }
                    state.operations.cancel_all_operations();
                    let _ = state.settings.save();
                }
                for (other_label, other_win) in app_handle.webview_windows() {
                    if other_label != "main" {
                        let _ = other_win.close();
                    }
                }
            }
        }
        _ => {}
    });
}

fn save_current_main_geometry(app_handle: &AppHandle) {
    let Some(win) = app_handle.get_webview_window("main") else {
        return;
    };
    if let Ok(size) = win.inner_size() {
        save_window_size(app_handle, "main", size);
    }
    if let Ok(pos) = win.outer_position() {
        save_window_position(app_handle, "main", pos);
    }
}

fn save_window_size(app_handle: &AppHandle, label: &str, size: PhysicalSize<u32>) {
    if size.width == 0 || size.height == 0 {
        return;
    }
    let Some(win) = app_handle.get_webview_window(label) else {
        return;
    };
    if win.is_minimized().unwrap_or(false) || win.is_maximized().unwrap_or(false) {
        return;
    }

    let scale = win.scale_factor().unwrap_or(1.0).max(1.0);
    let logical_w = (f64::from(size.width) / scale).round() as i32;
    let logical_h = (f64::from(size.height) / scale).round() as i32;
    if logical_w < 720 || logical_h < 480 {
        return;
    }

    if let Some(state) = app_handle.try_state::<AppState>() {
        state.settings.update_in_memory(|cfg| {
            if cfg.remember_window_size {
                cfg.window_width = logical_w;
                cfg.window_height = logical_h;
            }
        });
    }
}

fn save_window_position(app_handle: &AppHandle, label: &str, pos: PhysicalPosition<i32>) {
    if pos.x < -10_000 || pos.y < -10_000 {
        return;
    }
    let Some(win) = app_handle.get_webview_window(label) else {
        return;
    };
    if win.is_minimized().unwrap_or(false) || win.is_maximized().unwrap_or(false) {
        return;
    }

    let scale = win.scale_factor().unwrap_or(1.0).max(1.0);
    let logical_x = (f64::from(pos.x) / scale).round() as i32;
    let logical_y = (f64::from(pos.y) / scale).round() as i32;

    if let Some(state) = app_handle.try_state::<AppState>() {
        state.settings.update_in_memory(|cfg| {
            if cfg.remember_window_size {
                cfg.window_x = logical_x;
                cfg.window_y = logical_y;
            }
        });
    }
}

const fn solid_color(is_dark: bool) -> Color {
    if is_dark {
        Color(17, 18, 21, 255)
    } else {
        Color(236, 238, 242, 255)
    }
}

/// Определяет прозрачность окна и начальный цвет фона с учётом ОС.
/// На Linux прозрачный RGBA-буфер создаётся только при явно выбранном режиме `2` (под композиторный blur).
fn resolve_window_surface(label: &str, settings: &crate::AppSettings) -> (bool, Color) {
    let solid_bg = solid_color(settings.selected_theme_index != 0);

    #[cfg(target_os = "linux")]
    {
        let use_transparent = settings.selected_backdrop_index == 2;
        let store = LINUX_TRANSPARENT_WINDOWS.get_or_init(|| Mutex::new(HashSet::new()));
        if let Ok(mut guard) = store.lock() {
            if use_transparent {
                guard.insert(label.to_owned());
            } else {
                guard.remove(label);
            }
        }
        if use_transparent {
            (true, Color(0, 0, 0, 0))
        } else {
            (false, solid_bg)
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = label;
        let initial_bg = if settings.selected_backdrop_index == 3 {
            solid_bg
        } else {
            Color(0, 0, 0, 0)
        };
        (true, initial_bg)
    }
}

/// Вычисляет стартовый размер и позицию главного окна в зависимости от `remember_window_size`.
fn resolve_main_window_geometry(settings: &crate::AppSettings) -> (f64, f64, Option<(f64, f64)>) {
    if !settings.remember_window_size {
        return (DEFAULT_WIDTH, DEFAULT_HEIGHT, None);
    }
    let width = resolve_dimension(settings.window_width, DEFAULT_WIDTH, 720.0);
    let height = resolve_dimension(settings.window_height, DEFAULT_HEIGHT, 480.0);
    let has_saved_pos = !(settings.window_x == -1 && settings.window_y == -1)
        && (-10_000..=10_000).contains(&settings.window_x)
        && (-10_000..=10_000).contains(&settings.window_y);
    let pos = if has_saved_pos {
        Some((f64::from(settings.window_x), f64::from(settings.window_y)))
    } else {
        None
    };
    (width, height, pos)
}

#[cfg(target_os = "windows")]
fn attach_windows_taskbar(window: &WebviewWindow, state: &AppState) {
    if let Ok(hwnd) = window.hwnd() {
        state.taskbar.attach_window(hwnd.0 as isize);
    }
}

#[cfg(not(target_os = "windows"))]
fn attach_windows_taskbar(_window: &WebviewWindow, _state: &AppState) {}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn set_dwm_bool_attribute(
    window: &WebviewWindow,
    attribute: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE,
    enabled: bool,
) -> bool {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;

    let Ok(raw_hwnd) = window.hwnd() else {
        return false;
    };
    if raw_hwnd.0.is_null() {
        return false;
    }
    let hwnd = HWND(raw_hwnd.0);
    let flag: i32 = i32::from(enabled);
    // SAFETY: дескриптор `hwnd` принадлежит активному окну `WebviewWindow` и проверен на ненулевой
    // указатель; `flag` — локальное 4-байтовое значение Win32 `BOOL` с корректным выравниванием,
    // действительное на протяжении синхронного вызова `DwmSetWindowAttribute`.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute,
            std::ptr::addr_of!(flag).cast::<c_void>(),
            u32::try_from(size_of::<i32>()).unwrap_or(4),
        )
        .is_ok()
    }
}

#[cfg(target_os = "windows")]
fn set_window_cloak(window: &WebviewWindow, cloaked: bool) -> bool {
    set_dwm_bool_attribute(window, windows::Win32::Graphics::Dwm::DWMWA_CLOAK, cloaked)
}

#[cfg(not(target_os = "windows"))]
fn set_window_cloak(_window: &WebviewWindow, _cloaked: bool) -> bool {
    false
}

#[cfg(target_os = "windows")]
fn set_window_transitions_disabled(window: &WebviewWindow, disabled: bool) {
    let _ = set_dwm_bool_attribute(
        window,
        windows::Win32::Graphics::Dwm::DWMWA_TRANSITIONS_FORCEDISABLED,
        disabled,
    );
}

#[cfg(not(target_os = "windows"))]
fn set_window_transitions_disabled(_window: &WebviewWindow, _disabled: bool) {}

fn resolve_dimension(saved: i32, fallback: f64, min_allowed: f64) -> f64 {
    let val = f64::from(saved);
    if val >= min_allowed && val <= 10_000.0 {
        val
    } else {
        fallback
    }
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for byte in input.as_bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(*byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_dimension_validates_bounds_and_uses_fallback() {
        assert!((resolve_dimension(0, 1200.0, 720.0) - 1200.0).abs() < f64::EPSILON);
        assert!((resolve_dimension(1440, 1200.0, 720.0) - 1440.0).abs() < f64::EPSILON);
        assert!((resolve_dimension(200, 1200.0, 720.0) - 1200.0).abs() < f64::EPSILON);
    }

    #[test]
    fn resolve_main_window_geometry_resets_to_default_unless_remembered() {
        let mut settings = crate::AppSettings {
            window_width: 900,
            window_height: 620,
            window_x: 120,
            window_y: 80,
            remember_window_size: false,
            ..Default::default()
        };

        let (w, h, pos) = resolve_main_window_geometry(&settings);
        assert!((w - DEFAULT_WIDTH).abs() < f64::EPSILON);
        assert!((h - DEFAULT_HEIGHT).abs() < f64::EPSILON);
        assert!(pos.is_none());

        settings.remember_window_size = true;
        let (w2, h2, pos2) = resolve_main_window_geometry(&settings);
        assert!((w2 - 900.0).abs() < f64::EPSILON);
        assert!((h2 - 620.0).abs() < f64::EPSILON);
        assert_eq!(pos2, Some((120.0, 80.0)));

        settings.window_x = -1920;
        settings.window_y = -120;
        let (_, _, neg_pos) = resolve_main_window_geometry(&settings);
        assert_eq!(neg_pos, Some((-1920.0, -120.0)));
    }

    #[test]
    fn encode_uri_component_encodes_spaces_and_cyrillic() {
        let encoded = encode_uri_component("D:\\Видео\\test file.mkv");
        assert!(encoded.starts_with("D%3A%5C"));
        assert!(encoded.contains("test%20file.mkv"));
    }

    #[test]
    fn resolve_window_surface_tracks_backdrop_and_theme() {
        let mut settings = crate::AppSettings {
            selected_theme_index: 0,
            selected_backdrop_index: 3,
            ..Default::default()
        };
        let (transparent_solid, bg_solid) = resolve_window_surface("main", &settings);
        assert_eq!(bg_solid, Color(236, 238, 242, 255));
        #[cfg(target_os = "linux")]
        assert!(!transparent_solid);
        #[cfg(not(target_os = "linux"))]
        assert!(transparent_solid);

        settings.selected_theme_index = 1;
        settings.selected_backdrop_index = 2;
        let (transparent_acrylic, bg_acrylic) = resolve_window_surface("main", &settings);
        assert!(transparent_acrylic);
        assert_eq!(bg_acrylic, Color(0, 0, 0, 0));
    }
}
