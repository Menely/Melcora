//! Authentication, secret encryption (`AES-256-GCM` / `DPAPI`), and preset storage.

pub mod crypto;
pub(crate) mod secret_file;
pub mod store;

pub use store::AuthStore;

use serde::{Deserialize, Serialize};

/// Authentication preset for passing credentials to yt-dlp.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AuthPreset {
    /// User-defined preset name (e.g., `"Primary"`).
    #[serde(default)]
    pub name: String,
    /// Base resource URL (e.g., `"https://example.com"`).
    #[serde(default)]
    pub url: String,
    /// Username or email address.
    #[serde(default)]
    pub login: String,
    /// Password (stored on disk in encrypted `v2:` format).
    #[serde(default)]
    pub password: String,
}
