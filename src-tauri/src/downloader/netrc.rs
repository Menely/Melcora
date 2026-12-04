//! Временные приватные файлы netrc с владением на время операции.

use crate::auth::secret_file::create_private;
use crate::{MelcoraError, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use url::Url;

/// Страж файла netrc: удаляет секрет после завершения или отмены операции.
#[derive(Debug)]
pub struct NetrcGuard {
    path: PathBuf,
}

impl NetrcGuard {
    /// Создаёт уникальный файл в каталоге временных данных операции.
    pub fn new(temp_dir: &Path, url: &str, login: &str, password: &str) -> Result<Self> {
        Ok(Self {
            path: write_netrc(temp_dir, url, login, password)?,
        })
    }

    /// Возвращает путь для передачи в аргумент --netrc-location.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for NetrcGuard {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %error, "Не удалось удалить временный файл учётных данных");
        }
    }
}

/// Записывает уникальный приватный netrc; вызывающая сторона отвечает за удаление.
/// Для автоматического удаления во время операции используйте NetrcGuard.
pub fn write_netrc(directory: &Path, url: &str, login: &str, password: &str) -> Result<PathBuf> {
    let machine = extract_machine(url)?;
    let content = zeroize::Zeroizing::new(format!(
        "machine {machine} login {} password {}\n",
        encode_token(login)?,
        encode_token(password)?
    ));
    let (path, mut file) = create_private(directory, "netrc")?;
    let write = file
        .write_all(content.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = write {
        if let Err(cleanup) = std::fs::remove_file(&path) {
            tracing::warn!(error = %cleanup, "Не удалось удалить незавершённый файл учётных данных");
        }
        return Err(error.into());
    }
    Ok(path)
}

fn encode_token(value: &str) -> Result<String> {
    if value.chars().any(char::is_control) {
        return Err(MelcoraError::InvalidInput(
            "Учётные данные не должны содержать управляющие символы.".to_owned(),
        ));
    }
    if value.is_empty()
        || value
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '\"' | '\\' | '#'))
    {
        return Ok(format!(
            "\"{}\"",
            value.replace('\\', "\\\\").replace('\"', "\\\"")
        ));
    }
    Ok(value.to_owned())
}

fn extract_machine(raw_url: &str) -> Result<String> {
    let parsed = Url::parse(raw_url.trim()).map_err(|_| {
        MelcoraError::InvalidInput(
            "Адрес узла авторизации имеет некорректный формат URL".to_owned(),
        )
    })?;
    let host = parsed.host_str().unwrap_or("").trim();
    if host.is_empty() {
        return Err(MelcoraError::InvalidInput(
            "Адрес узла авторизации не содержит имя хоста".to_owned(),
        ));
    }
    Ok(host.to_owned())
}
