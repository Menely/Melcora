//! Окружение рабочих CLI-процессов без изменения окружения Melcora и профиля пользователя.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// Возвращает каталоги временных данных и кешей дочерней утилиты.
pub fn child_environment(temp: &Path, workspace: &Path) -> BTreeMap<String, String> {
    let mut environment = BTreeMap::new();
    for key in ["TMP", "TEMP", "TMPDIR", "MAGICK_TEMPORARY_PATH"] {
        environment.insert(key.to_owned(), workspace.to_string_lossy().into_owned());
    }
    let cache = temp.join("cache");
    for (key, path) in [
        ("XDG_CACHE_HOME", cache.clone()),
        ("DENO_DIR", cache.join("deno")),
    ] {
        environment.insert(key.to_owned(), path.to_string_lossy().into_owned());
    }
    environment
}

/// Владеет рабочим каталогом утилиты и удаляет только его после завершения дерева.
pub(crate) struct ProcessWorkspace {
    path: PathBuf,
}
impl ProcessWorkspace {
    pub(crate) fn create(temp: &Path) -> std::io::Result<Self> {
        let path = temp
            .join("process")
            .join(uuid::Uuid::new_v4().simple().to_string());
        std::fs::create_dir_all(&path)?;
        let workspace = Self { path };
        for directory in [
            temp.join("cache").join("deno"),
            temp.join("cache").join("yt-dlp"),
        ] {
            std::fs::create_dir_all(directory)?;
        }
        Ok(workspace)
    }
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}
impl Drop for ProcessWorkspace {
    fn drop(&mut self) {
        if std::fs::remove_dir_all(&self.path).is_ok() || !self.path.exists() {
            return;
        }
        let path = self.path.clone();
        let fallback = path.clone();
        // Завершение Win32 Job асинхронно: открытые дескрипторы могут кратковременно мешать удалению.
        if let Err(error) = std::thread::Builder::new().name("melcora-temp-cleanup".to_owned()).spawn(move || {
            for _ in 0..40 {
                match std::fs::remove_dir_all(&path) {
                    Ok(()) => return,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
                }
            }
            tracing::warn!(path=%path.display(),"Рабочий каталог всё ещё занят после завершения процесса; его можно удалить очисткой temp");
        }) {
            tracing::warn!(error=%error,path=%fallback.display(),"Не удалось запустить повторную очистку рабочего каталога");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn cleanup_retries_until_windows_releases_a_file() -> std::io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let root = tempfile::TempDir::new()?;
        let workspace = ProcessWorkspace::create(root.path())?;
        let path = workspace.path().to_path_buf();
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(path.join("busy.tmp"))?;
        drop(workspace);
        assert!(path.exists());
        drop(file);
        for _ in 0..100 {
            if !path.exists() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(std::io::Error::other(
            "Рабочий каталог не очищен после освобождения дескриптора",
        ))
    }

    #[test]
    fn child_paths_are_contained_and_user_profile_is_not_overridden() {
        let root = PathBuf::from("portable-temp");
        let workspace = root.join("process").join("run");
        let env = child_environment(&root, &workspace);
        assert_eq!(
            env.get("TMPDIR"),
            Some(&workspace.to_string_lossy().into_owned())
        );
        assert_eq!(
            env.get("DENO_DIR"),
            Some(
                &root
                    .join("cache")
                    .join("deno")
                    .to_string_lossy()
                    .into_owned()
            )
        );
        assert!(!env.contains_key("HOME"));
        assert!(!env.contains_key("USERPROFILE"));
        assert!(!env.contains_key("XDG_CONFIG_HOME"));
    }
}
