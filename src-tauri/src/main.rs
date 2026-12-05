//! Точка входа настольного приложения Melcora на базе Tauri v2.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn configure_linux_webkit_env() {
    use std::path::Path;

    // На части конфигураций Linux (Wayland + проприетарный драйвер NVIDIA) DMA-BUF рендер
    // и explicit sync в WebKitGTK 4.1 вызывают чёрное окно, сбой композитинга или Error 71.
    // Отключаем их автоматически, только если переменные не заданы вручную и в системе есть NVIDIA.
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let has_nvidia =
        Path::new("/proc/driver/nvidia/version").exists() || Path::new("/dev/nvidia0").exists();
    if is_wayland && has_nvidia {
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            // SAFETY: вызывается строго в начале `main()` в однопоточном контексте до запуска Tauri
            // и создания любых фоновых потоков.
            unsafe {
                std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            }
        }
        if std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_none() {
            // SAFETY: вызывается строго в начале `main()` в однопоточном контексте до запуска Tauri
            // и создания любых фоновых потоков.
            unsafe {
                std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
            }
        }
    }
}

fn main() {
    if let Some(code) = melcora_lib::mediainfo_native::run_helper_if_requested() {
        std::process::exit(code);
    }
    #[cfg(target_os = "linux")]
    configure_linux_webkit_env();

    melcora_lib::run();
}
