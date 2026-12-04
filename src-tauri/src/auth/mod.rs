//! Авторизация, шифрование секретов (`AES-256-GCM` / `DPAPI`) и хранилище пресетов.

pub mod crypto;
pub(crate) mod secret_file;
pub mod store;

pub use store::AuthStore;

use serde::{Deserialize, Serialize};

/// Пресет авторизации для передачи учётных данных в yt-dlp.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AuthPreset {
    /// Пользовательское имя пресета (например, `"Основной"`).
    #[serde(default)]
    pub name: String,
    /// Базовый URL ресурса (например, `"https://example.com"`).
    #[serde(default)]
    pub url: String,
    /// Логин или адрес электронной почты.
    #[serde(default)]
    pub login: String,
    /// Пароль (в файле хранится в зашифрованном формате `v2:`).
    #[serde(default)]
    pub password: String,
}
