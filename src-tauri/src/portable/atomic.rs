//! Атомарная запись конфигурационных файлов.
use super::TEMP_COUNTER;
use crate::{MelcoraError, Result};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    process,
    sync::atomic::Ordering,
};
use tracing::error;
/// Атомарно записывает байты в целевой файл через временный файл и переименование.
pub fn write_atomic(target_path: &Path, content: &[u8]) -> Result<()> {
    if let Some(parent) = target_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = target_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("melcora");
    let temp_name = format!("{file_name}.{}.{}.tmp", process::id(), seq);
    let temp_path = target_path.with_file_name(temp_name);

    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp_path)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_path, target_path)?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        error!(
            error = %err,
            path = %target_path.display(),
            "Не удалось атомарно записать файл"
        );
        return Err(MelcoraError::Io(err));
    }

    Ok(())
}
