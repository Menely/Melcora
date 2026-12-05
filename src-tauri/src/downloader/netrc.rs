//! Temporary private netrc files scoped to an operation's lifetime.

use crate::auth::secret_file::create_private;
use crate::{MelcoraError, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use url::Url;

/// Guard for a temporary netrc file: removes the secret when the operation finishes or is cancelled.
#[derive(Debug)]
pub struct NetrcGuard {
    path: PathBuf,
}

impl NetrcGuard {
    /// Creates a unique netrc file inside the operation's temporary directory.
    pub fn new(temp_dir: &Path, url: &str, login: &str, password: &str) -> Result<Self> {
        Ok(Self {
            path: write_netrc(temp_dir, url, login, password)?,
        })
    }

    /// Returns the path to pass to `--netrc-location`.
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
            tracing::warn!(error = %error, "Failed to remove temporary credentials file");
        }
    }
}

/// Writes a unique private netrc file; the caller is responsible for cleanup.
/// Use `NetrcGuard` for automatic removal during an operation.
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
            tracing::warn!(error = %cleanup, "Failed to remove incomplete credentials file");
        }
        return Err(error.into());
    }
    Ok(path)
}

fn encode_token(value: &str) -> Result<String> {
    if value.chars().any(char::is_control) {
        return Err(MelcoraError::InvalidInput(
            "Credentials must not contain control characters.".to_owned(),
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
            "Authentication host address has an invalid URL format".to_owned(),
        )
    })?;
    let host = parsed.host_str().unwrap_or("").trim();
    if host.is_empty() {
        return Err(MelcoraError::InvalidInput(
            "Authentication host URL does not contain a hostname".to_owned(),
        ));
    }
    Ok(host.to_owned())
}
