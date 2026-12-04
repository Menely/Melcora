//! Кроссплатформенное открытие каталогов и выделение файлов в системном файловом менеджере.

use std::path::Path;
use std::process::Command;
use tracing::{error, warn};

/// Открывает каталог или файл в системном файловом менеджере по умолчанию.
pub fn open_directory(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        warn!("Попытка открыть пустой путь в файловом менеджере");
        return false;
    }

    #[cfg(target_os = "windows")]
    let spawn_result = Command::new("explorer.exe").arg(path).spawn();

    #[cfg(target_os = "macos")]
    let spawn_result = Command::new("open").arg(path).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let spawn_result = Command::new("xdg-open").arg(path).spawn();

    match spawn_result {
        Ok(_) => true,
        Err(err) => {
            error!(
                error = %err,
                path = %path.display(),
                "Не удалось открыть каталог в системном файловом менеджере"
            );
            false
        }
    }
}

/// Открывает системный файловый менеджер и выделяет указанный файл.
pub fn open_file_location(file_path: &Path) -> bool {
    if file_path.as_os_str().is_empty() {
        warn!("Попытка выделить пустой путь к файлу");
        return false;
    }

    #[cfg(target_os = "windows")]
    let spawn_result = Command::new("explorer.exe")
        .arg(format!("/select,{}", file_path.display()))
        .spawn();

    #[cfg(target_os = "macos")]
    let spawn_result = Command::new("open").arg("-R").arg(file_path).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let spawn_result: std::io::Result<()> = {
        let dir = file_path.parent().unwrap_or(file_path).to_path_buf();
        let file_uri = url::Url::from_file_path(file_path)
            .ok()
            .map(|u| u.to_string());
        std::thread::spawn(move || {
            if let Some(uri) = file_uri {
                let dbus_arg = format!("[\"{uri}\"]");
                if let Ok(output) = Command::new("gdbus")
                    .stdin(std::process::Stdio::null())
                    .args([
                        "call",
                        "--session",
                        "--dest",
                        "org.freedesktop.FileManager1",
                        "--object-path",
                        "/org/freedesktop/FileManager1",
                        "--method",
                        "org.freedesktop.FileManager1.ShowItems",
                        &dbus_arg,
                        "",
                    ])
                    .output()
                    && output.status.success()
                {
                    return;
                }
            }
            if let Err(err) = Command::new("xdg-open").arg(&dir).spawn() {
                warn!(
                    error = %err,
                    path = %dir.display(),
                    "Не удалось открыть каталог через xdg-open"
                );
            }
        });
        Ok(())
    };

    match spawn_result {
        Ok(_) => true,
        Err(err) => {
            warn!(
                error = %err,
                path = %file_path.display(),
                "Не удалось открыть расположение файла в проводнике"
            );
            false
        }
    }
}
