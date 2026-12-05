//! Выбор переносимых каталогов и платформенный откат при read-only запуске.
use super::{TEMP_COUNTER, TEMP_FOLDER_NAME, WRITE_PROBE_PREFIX};
use crate::{MelcoraError, Result};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use std::{process, sync::atomic::Ordering};
use tracing::{debug, error};
/// Каталоги хранения переносимых данных программы и временных файлов.
pub trait AppPaths: Send + Sync {
    /// Каталог данных программы: настройки, статистика, журналы, авторизация.
    fn data_directory(&self) -> &Path;

    /// Каталог временных файлов (профили утилит, `yt-dlp-shim`, кэш WebView).
    fn temp_directory(&self) -> &Path;
}

/// Реализация [`AppPaths`], хранящая данные рядом с исполняемым файлом
/// (либо в заданном базовом каталоге для тестов).
#[derive(Debug, Clone)]
pub struct PortablePaths {
    data_directory: PathBuf,
    temp_directory: PathBuf,
}

impl PortablePaths {
    /// Определяет каталоги данных относительно расположения текущего исполняемого файла.
    /// На Linux/macOS (при запуске из read-only каталогов ОС, `AppImage` или `.app`-бандла)
    /// и в защищённых каталогах Windows автоматически переключается на пользовательский каталог.
    pub fn from_executable() -> Result<Self> {
        let exe_path = std::env::current_exe()?;
        let base_dir = exe_path.parent().map(Path::to_path_buf).ok_or_else(|| {
            MelcoraError::InvalidInput(
                "Не удалось определить каталог исполняемого файла".to_owned(),
            )
        })?;

        if can_use_portable_exe_dir(&base_dir) {
            return Ok(Self::from_base_dir(base_dir));
        }

        let (data_directory, temp_directory) = resolve_user_data_and_temp_dirs();
        ensure_writable(
            &data_directory,
            "данных программы (пользовательский каталог)",
        );
        ensure_writable(
            &temp_directory,
            "временных файлов (пользовательский каталог)",
        );

        Ok(Self {
            data_directory,
            temp_directory,
        })
    }

    /// Инициализирует пути относительно переданного базового каталога и проверяет права на запись.
    #[must_use]
    pub fn from_base_dir(base_dir: impl Into<PathBuf>) -> Self {
        let data_directory = base_dir.into();
        let temp_directory = data_directory.join(TEMP_FOLDER_NAME);

        ensure_writable(&data_directory, "данных программы");
        ensure_writable(&temp_directory, "временных файлов");

        Self {
            data_directory,
            temp_directory,
        }
    }

    /// Возвращает путь к каталогу журналов (`logs/` рядом с данными программы).
    #[must_use]
    pub fn logs_directory(&self) -> PathBuf {
        self.data_directory.join("logs")
    }
}

impl AppPaths for PortablePaths {
    fn data_directory(&self) -> &Path {
        &self.data_directory
    }

    fn temp_directory(&self) -> &Path {
        &self.temp_directory
    }
}

fn ensure_writable(directory: &Path, purpose: &str) {
    if let Err(err) = try_probe_directory(directory) {
        error!(
            error = %err,
            purpose = purpose,
            directory = %directory.display(),
            "Каталог недоступен для записи. Данные сохраняться не будут."
        );
    } else {
        debug!(
            purpose = purpose,
            directory = %directory.display(),
            "Каталог доступен для записи"
        );
    }
}

fn try_probe_directory(directory: &Path) -> std::io::Result<()> {
    fs::create_dir_all(directory)?;
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let probe_path = directory.join(format!("{WRITE_PROBE_PREFIX}{}-{seq}.tmp", process::id()));

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)?;
    file.write_all(&[0])?;
    drop(file);
    fs::remove_file(&probe_path)?;
    Ok(())
}

fn is_system_installation(directory: &Path) -> bool {
    #[cfg(windows)]
    {
        let normalized = PathBuf::from(directory.to_string_lossy().to_lowercase());
        [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
        ]
        .iter()
        .any(|key| {
            std::env::var_os(key)
                .filter(|value| !value.is_empty())
                .is_some_and(|root| {
                    normalized.starts_with(PathBuf::from(root.to_string_lossy().to_lowercase()))
                })
        })
    }
    #[cfg(target_os = "linux")]
    {
        ["/usr", "/bin", "/sbin", "/lib", "/lib64", "/opt"]
            .iter()
            .any(|root| directory.starts_with(root))
    }
    #[cfg(target_os = "macos")]
    {
        ["/System", "/Library", "/usr", "/Applications"]
            .iter()
            .any(|root| directory.starts_with(root))
    }
}

fn can_use_portable_exe_dir(exe_dir: &Path) -> bool {
    if is_system_installation(exe_dir) {
        return false;
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPIMAGE").is_some() {
        return false;
    }

    #[cfg(target_os = "macos")]
    if is_inside_macos_app_bundle(exe_dir) {
        return false;
    }

    let temp_dir = exe_dir.join(TEMP_FOLDER_NAME);
    try_probe_directory(exe_dir).is_ok() && try_probe_directory(&temp_dir).is_ok()
}

#[cfg(target_os = "macos")]
fn is_inside_macos_app_bundle(dir: &Path) -> bool {
    let normalized = dir.to_string_lossy();
    normalized.contains(".app/Contents/MacOS")
}

fn resolve_user_data_and_temp_dirs() -> (PathBuf, PathBuf) {
    #[cfg(target_os = "windows")]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA")
            && !local_app_data.is_empty()
        {
            let data = PathBuf::from(local_app_data).join("Melcora");
            let temp = data.join(TEMP_FOLDER_NAME);
            return (data, temp);
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME")
            && !home.is_empty()
        {
            let home_dir = PathBuf::from(home);
            let data = home_dir
                .join("Library")
                .join("Application Support")
                .join("Melcora");
            let temp = home_dir.join("Library").join("Caches").join("Melcora");
            return (data, temp);
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let home_dir = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let data = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home_dir.as_ref().map(|h| h.join(".local").join("share")))
            .map(|base| base.join("melcora"));
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home_dir.as_ref().map(|h| h.join(".cache")))
            .map(|base| base.join("melcora"));

        if let Some(data_dir) = data {
            let temp_dir = cache
                .map(|c| c.join(TEMP_FOLDER_NAME))
                .unwrap_or_else(|| data_dir.join(TEMP_FOLDER_NAME));
            return (data_dir, temp_dir);
        }
    }

    let fallback = std::env::temp_dir().join("Melcora");
    let temp = fallback.join(TEMP_FOLDER_NAME);
    (fallback, temp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn portable_paths_uses_writable_base_dir_and_creates_temp() {
        let Ok(tmp) = TempDir::new() else {
            return;
        };
        assert!(can_use_portable_exe_dir(tmp.path()));
        let paths = PortablePaths::from_base_dir(tmp.path());
        assert_eq!(paths.data_directory(), tmp.path());
        assert_eq!(paths.temp_directory(), tmp.path().join("temp"));
        assert_eq!(paths.logs_directory(), tmp.path().join("logs"));
    }

    #[test]
    fn system_installation_never_uses_executable_directory_for_data() {
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            assert!(is_system_installation(
                &PathBuf::from(root).join("System32")
            ));
        }
        #[cfg(target_os = "linux")]
        assert!(is_system_installation(Path::new("/usr/bin")));
        #[cfg(target_os = "macos")]
        assert!(is_system_installation(Path::new(
            "/Applications/Melcora.app/Contents/MacOS"
        )));
    }

    #[test]
    fn fallback_user_dirs_resolve_non_empty_paths() {
        let (data, temp) = resolve_user_data_and_temp_dirs();
        assert!(!data.as_os_str().is_empty());
        assert!(!temp.as_os_str().is_empty());
    }
}
