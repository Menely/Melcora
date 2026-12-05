//! Desktop application entry point for Melcora built on Tauri v2.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn configure_linux_webkit_env() {
    use std::path::Path;

    // On some Linux setups (Wayland + proprietary NVIDIA driver), WebKitGTK 4.1's DMA-BUF
    // renderer and explicit sync cause a black window, compositing glitches, or Error 71.
    // Disable them automatically only when unset by the user and NVIDIA is present.
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let has_nvidia =
        Path::new("/proc/driver/nvidia/version").exists() || Path::new("/dev/nvidia0").exists();
    if is_wayland && has_nvidia {
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            // SAFETY: Called strictly at the start of `main()` in a single-threaded context
            // before launching Tauri or spawning any background threads.
            unsafe {
                std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            }
        }
        if std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_none() {
            // SAFETY: Called strictly at the start of `main()` in a single-threaded context
            // before launching Tauri or spawning any background threads.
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
