//! Резервирование имён и публикация результатов параллельных заданий.
use std::{
    fs,
    path::{Path, PathBuf},
};
use tracing::warn;
/// Резерв выходного имени между параллельными заданиями и экземплярами приложения.
pub struct OutputReservation {
    path: PathBuf,
    marker: PathBuf,
    overwrite: bool,
}
impl OutputReservation {
    /// Резервирует свободное имя, не меняя существующий результат.
    pub fn acquire(path: PathBuf, overwrite: bool) -> std::io::Result<Self> {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = path.extension().unwrap_or_default().to_string_lossy();
        for index in 0..10000 {
            let candidate = if index == 0 {
                path.clone()
            } else {
                parent.join(format!("{stem}_{index}.{ext}"))
            };
            if !overwrite && candidate.exists() {
                continue;
            }
            let mut marker_name = candidate.as_os_str().to_os_string();
            marker_name.push(".melcora-reserved");
            let marker = PathBuf::from(marker_name);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&marker)
            {
                Ok(_) => {
                    return Ok(Self {
                        path: candidate,
                        marker,
                        overwrite,
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(std::io::Error::other(
            "Не удалось зарезервировать имя результата",
        ))
    }
    /// Возвращает зарезервированный путь результата.
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// Фиксирует проверенный результат с соблюдением запрета перезаписи.
    pub fn commit(&self, source: &Path) -> std::io::Result<()> {
        super::commit::commit(source, &self.path, self.overwrite)
    }
}
impl Drop for OutputReservation {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_file(&self.marker) {
            warn!(error=%err,"Не удалось освободить резерв имени результата");
        }
    }
}
