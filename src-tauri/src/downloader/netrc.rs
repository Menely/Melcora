//! Формирование файла `netrc` для безопасной передачи логина и пароля
//! внешним инструментам без утечки через аргументы командной строки.

use crate::portable::write_atomic;
use crate::{MelcoraError, Result};
use std::path::{Path, PathBuf};
use tracing::debug;
use url::Url;

const NETRC_FILE_NAME: &str = "netrc";

/// Записывает учётные данные для хоста из `url` в файл `netrc` внутри `data_dir`
/// и возвращает путь к созданному файлу.
pub fn write_netrc(data_dir: &Path, url: &str, login: &str, password: &str) -> Result<PathBuf> {
    let machine = extract_machine(url)?;
    let netrc_path = data_dir.join(NETRC_FILE_NAME);
    let content = format!("machine {machine} login {login} password {password}\n");

    write_atomic(&netrc_path, content.as_bytes())?;
    restrict_permissions(&netrc_path);

    debug!(path = %netrc_path.display(), host = %machine, "Файл netrc успешно обновлён");
    Ok(netrc_path)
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

fn restrict_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(path, perms);
        }
    }

    #[cfg(not(unix))]
    {
        let _ = path;
    }
}
