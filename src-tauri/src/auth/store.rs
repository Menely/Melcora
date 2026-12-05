//! Authentication preset storage (`auth_data.json` + `auth_data.key`)
//! preserving undecryptable `v2:` cipher blobs without data loss.

use crate::auth::crypto;
use crate::portable::write_atomic;
use crate::{AppPaths, AuthPreset, MelcoraError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tracing::{error, warn};

const AUTH_FILE_NAME: &str = "auth_data.json";
const MASTER_KEY_FILE_NAME: &str = "auth_data.key";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct AuthFileData {
    auth_presets: Vec<AuthPreset>,
    selected_auth_preset_index: i32,
}

impl Default for AuthFileData {
    fn default() -> Self {
        Self {
            auth_presets: Vec::new(),
            selected_auth_preset_index: -1,
        }
    }
}

#[derive(Debug, Default)]
struct AuthState {
    presets: Vec<AuthPreset>,
    selected_index: i32,
    undecryptable_passwords: HashSet<String>,
}

/// Thread-safe authentication preset manager with transparent password encryption.
pub struct AuthStore {
    auth_file_path: PathBuf,
    master_key_path: PathBuf,
    state: OnceLock<Mutex<AuthState>>,
    persistence: Mutex<()>,
}

impl std::fmt::Debug for AuthStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthStore")
            .field("auth_file_path", &self.auth_file_path)
            .finish_non_exhaustive()
    }
}

impl AuthStore {
    /// Initializes the store from the default `auth_data.json` and `auth_data.key` files.
    #[must_use]
    pub fn load(app_paths: &Arc<dyn AppPaths>) -> Self {
        let store = Self::lazy(app_paths);
        let _ = store.state_mutex();
        store
    }

    /// Creates a store whose disk read and key decryption run lazily on first access.
    #[must_use]
    pub fn lazy(app_paths: &Arc<dyn AppPaths>) -> Self {
        let auth_file_path = app_paths.data_directory().join(AUTH_FILE_NAME);
        let master_key_path = app_paths.data_directory().join(MASTER_KEY_FILE_NAME);
        Self {
            auth_file_path,
            master_key_path,
            state: OnceLock::new(),
            persistence: Mutex::new(()),
        }
    }

    /// Initializes the store from explicit data and master key file paths.
    #[must_use]
    pub fn load_from_paths(auth_file_path: PathBuf, master_key_path: PathBuf) -> Self {
        let state = OnceLock::new();
        let _ = state.set(Mutex::new(load_auth_state(
            &auth_file_path,
            &master_key_path,
        )));
        Self {
            auth_file_path,
            master_key_path,
            state,
            persistence: Mutex::new(()),
        }
    }

    fn state_mutex(&self) -> &Mutex<AuthState> {
        self.state.get_or_init(|| {
            Mutex::new(load_auth_state(&self.auth_file_path, &self.master_key_path))
        })
    }

    /// Returns a snapshot of the preset list and selected preset index.
    #[must_use]
    pub fn snapshot(&self) -> (Vec<AuthPreset>, i32) {
        self.state_mutex()
            .lock()
            .map(|guard| (guard.presets.clone(), guard.selected_index))
            .unwrap_or_else(|_| (Vec::new(), -1))
    }

    /// Returns the preset at the currently selected index if it is valid and decrypted.
    #[must_use]
    pub fn selected_preset(&self) -> Option<AuthPreset> {
        let guard = self.state_mutex().lock().ok()?;
        let idx = usize::try_from(guard.selected_index).ok()?;
        let preset = guard.presets.get(idx)?;
        if guard.undecryptable_passwords.contains(&preset.password)
            && crypto::is_encrypted_blob(&preset.password)
        {
            return None;
        }
        Some(preset.clone())
    }

    /// Replaces the presets and selected index in memory.
    pub fn replace_all(&self, presets: Vec<AuthPreset>, selected_index: i32) {
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        self.replace_in_memory(presets, selected_index);
    }

    fn replace_in_memory(&self, presets: Vec<AuthPreset>, selected_index: i32) {
        let mut guard = self.state_mutex().lock().unwrap_or_else(|p| p.into_inner());
        guard.presets = presets;
        guard.selected_index = selected_index;
    }

    /// Encrypts passwords and atomically saves `auth_data.json` without corrupting
    /// undecryptable `v2:` entries from other machines/keys.
    /// Serializes replacing and saving presets as a single operation.
    pub fn replace_and_save(&self, presets: Vec<AuthPreset>, selected_index: i32) -> Result<()> {
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        self.replace_in_memory(presets, selected_index);
        self.save_locked()
    }

    /// Encrypts and saves the current presets, serializing writes across windows.
    pub fn save(&self) -> Result<()> {
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        self.save_locked()
    }

    fn save_locked(&self) -> Result<()> {
        let snapshot = {
            let mut guard = self.state_mutex().lock().unwrap_or_else(|p| p.into_inner());
            let mut encoded_presets = Vec::with_capacity(guard.presets.len());

            for preset in &guard.presets {
                let password = if guard.undecryptable_passwords.contains(&preset.password)
                    && crypto::is_encrypted_blob(&preset.password)
                {
                    preset.password.clone()
                } else {
                    crypto::encrypt(&preset.password, &self.master_key_path)?
                };

                encoded_presets.push(AuthPreset {
                    name: preset.name.clone(),
                    url: preset.url.clone(),
                    login: preset.login.clone(),
                    password,
                });
            }

            let still_encrypted: HashSet<String> = guard
                .presets
                .iter()
                .filter(|preset| {
                    guard.undecryptable_passwords.contains(&preset.password)
                        && crypto::is_encrypted_blob(&preset.password)
                })
                .map(|preset| preset.password.clone())
                .collect();
            guard.undecryptable_passwords = still_encrypted;

            AuthFileData {
                auth_presets: encoded_presets,
                selected_auth_preset_index: guard.selected_index,
            }
        };

        let json =
            serde_json::to_string_pretty(&snapshot).map_err(|err| MelcoraError::ParseError {
                context: AUTH_FILE_NAME.to_owned(),
                message: err.to_string(),
            })?;
        write_atomic(&self.auth_file_path, json.as_bytes())
    }
}

fn load_auth_state(auth_file_path: &Path, master_key_path: &Path) -> AuthState {
    if !auth_file_path.is_file() {
        return AuthState::default();
    }

    let json = match fs::read_to_string(auth_file_path) {
        Ok(txt) => txt,
        Err(err) => {
            error!(error = %err, file = %auth_file_path.display(), "Failed to read authentication file");
            return AuthState::default();
        }
    };

    let mut data = match serde_json::from_str::<AuthFileData>(&json) {
        Ok(parsed) => parsed,
        Err(err) => {
            error!(error = %err, file = %auth_file_path.display(), "Invalid JSON in authentication file");
            return AuthState::default();
        }
    };

    let mut undecryptable = HashSet::new();
    for preset in &mut data.auth_presets {
        if preset.password.is_empty() {
            continue;
        }
        match crypto::decrypt(&preset.password, master_key_path) {
            Ok(plain) => preset.password = plain,
            Err(err) => {
                undecryptable.insert(preset.password.clone());
                warn!(
                    preset = %preset.name,
                    reason = %err,
                    "Preset password could not be decrypted; original cipher blob preserved"
                );
            }
        }
    }

    AuthState {
        presets: data.auth_presets,
        selected_index: data.selected_auth_preset_index,
        undecryptable_passwords: undecryptable,
    }
}
