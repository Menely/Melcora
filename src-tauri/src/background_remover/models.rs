//! Curated ONNX model catalog and portable downloader for Background Remover (`rembg`).
//!
//! Models are stored flat under `<data_directory>/models/background-remover/<id>.onnx`
//! and exposed to `rembg` via `U2NET_HOME` so both legacy and v2 `rembg` locate them
//! without silent downloads into the user's home directory.

use crate::error::{MelcoraError, Result};
use crate::portable::AppPaths;
use crate::portable::output_path::TempFileGuard;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

/// Folder name directly under the portable data root (`models/background-remover/`).
pub const MODELS_ROOT_FOLDER: &str = "models";
/// Tool-specific subdirectory under `models/`.
pub const TOOL_MODELS_SUBFOLDER: &str = "background-remover";

const MODEL_RELEASE_PREFIX: &str = "https://github.com/danielgatis/rembg/releases/download/v0.0.0/";
const MAX_MODEL_BYTES: u64 = 1024 * 1024 * 1024;
const MIN_MODEL_BYTES: u64 = 1024 * 1024;
const PROGRESS_THROTTLE: Duration = Duration::from_millis(120);

/// Static descriptor for a supported `rembg` ONNX model.
#[derive(Debug, Clone, Copy)]
pub struct ModelCatalogEntry {
    /// Model identifier passed to `rembg p -m <id>`.
    pub id: &'static str,
    /// Flat filename expected inside `U2NET_HOME`.
    pub file_name: &'static str,
    /// Verified direct download URL from the upstream `v0.0.0` release tag.
    pub download_url: &'static str,
    /// Approximate download size in bytes shown before downloading.
    pub estimated_size_bytes: u64,
    /// Short specialization hint key (`general`, `fast`, `anime`, `portrait`, `quality`).
    pub category: &'static str,
}

/// Curated set of general-purpose, fast, anime, portrait, and high-detail models.
pub const MODEL_CATALOG: &[ModelCatalogEntry] = &[
    ModelCatalogEntry {
        id: "u2net",
        file_name: "u2net.onnx",
        download_url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx",
        estimated_size_bytes: 175_997_641,
        category: "general",
    },
    ModelCatalogEntry {
        id: "u2netp",
        file_name: "u2netp.onnx",
        download_url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx",
        estimated_size_bytes: 4_574_861,
        category: "fast",
    },
    ModelCatalogEntry {
        id: "isnet-anime",
        file_name: "isnet-anime.onnx",
        download_url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/isnet-anime.onnx",
        estimated_size_bytes: 176_069_933,
        category: "anime",
    },
    ModelCatalogEntry {
        id: "u2net_human_seg",
        file_name: "u2net_human_seg.onnx",
        download_url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net_human_seg.onnx",
        estimated_size_bytes: 175_997_641,
        category: "portrait",
    },
    ModelCatalogEntry {
        id: "birefnet-general-lite",
        file_name: "birefnet-general-lite.onnx",
        download_url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-general-bb_swin_v1_tiny-epoch_232.onnx",
        estimated_size_bytes: 224_005_088,
        category: "quality",
    },
];

/// Runtime status of a single model returned to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BgModelInfo {
    /// Model identifier (`u2net`, `u2netp`, ...).
    pub id: String,
    /// Expected flat `.onnx` filename inside `models/background-remover/`.
    pub file_name: String,
    /// Specialization category (`general`, `fast`, `anime`, `portrait`, `quality`).
    pub category: String,
    /// Estimated file size in bytes.
    pub estimated_size_bytes: u64,
    /// Whether a valid local `.onnx` file is currently present on disk.
    pub downloaded: bool,
    /// Actual file size in bytes on disk when downloaded.
    pub size_bytes: Option<u64>,
    /// Absolute local target path for this model file.
    pub local_path: String,
}

/// Progress event emitted while downloading a model file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BgModelProgress {
    /// Caller operation UUID assigned at the IPC boundary.
    pub operation_id: String,
    /// Model identifier being downloaded.
    pub model_id: String,
    /// Lifecycle phase (`download`, `verify`, or `complete`).
    pub phase: String,
    /// Bytes written so far.
    pub downloaded_bytes: u64,
    /// Total expected bytes (`0` if the server omitted `Content-Length`).
    pub total_bytes: u64,
}

/// Returns the portable directory storing flat `.onnx` model files for Background Remover.
#[must_use]
pub fn models_directory(app_paths: &dyn AppPaths) -> PathBuf {
    app_paths
        .data_directory()
        .join(MODELS_ROOT_FOLDER)
        .join(TOOL_MODELS_SUBFOLDER)
}

/// Looks up a curated model entry by its exact identifier.
#[must_use]
pub fn find_model_entry(model_id: &str) -> Option<&'static ModelCatalogEntry> {
    MODEL_CATALOG.iter().find(|entry| entry.id == model_id)
}

/// Validates that a model URL strictly points to the upstream `v0.0.0` release directory.
#[must_use]
pub fn allowed_model_url(value: &str) -> bool {
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("github.com")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && value.starts_with(MODEL_RELEASE_PREFIX)
        && url
            .path_segments()
            .is_some_and(|segments| segments.count() == 6)
        && url.path().ends_with(".onnx")
}

/// Resolves the local file path for an allowlisted model identifier.
pub fn model_file_path(app_paths: &dyn AppPaths, model_id: &str) -> Result<PathBuf> {
    let entry = find_model_entry(model_id)
        .ok_or_else(|| MelcoraError::InvalidInput(format!("Unknown model: {model_id}")))?;
    Ok(models_directory(app_paths).join(entry.file_name))
}

/// Manages curated `rembg` ONNX model weights under `models/background-remover/`.
pub struct BgModelManager {
    app_paths: Arc<dyn AppPaths>,
    client: Option<reqwest::Client>,
    busy: Arc<Mutex<Option<String>>>,
}

impl BgModelManager {
    /// Creates a new model manager with a restricted HTTPS redirect client.
    #[must_use]
    pub fn new(app_paths: Arc<dyn AppPaths>) -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Melcora-bg-model-manager")
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(1800))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                let url = attempt.url();
                let permitted = matches!(
                    url.host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                );
                if attempt.previous().len() >= 5 || url.scheme() != "https" || !permitted {
                    attempt.error("Forbidden model download redirect")
                } else {
                    attempt.follow()
                }
            }))
            .build();
        let client = match client {
            Ok(client) => Some(client),
            Err(error) => {
                warn!(%error, "Failed to initialize model download HTTP client");
                None
            }
        };
        Self {
            app_paths,
            client,
            busy: Arc::new(Mutex::new(None)),
        }
    }

    /// Returns the portable directory path where model files are stored.
    #[must_use]
    pub fn directory(&self) -> PathBuf {
        models_directory(self.app_paths.as_ref())
    }

    /// Lists every curated model and its current installation state on disk.
    #[must_use]
    pub fn list_models(&self) -> Vec<BgModelInfo> {
        let dir = self.directory();
        MODEL_CATALOG
            .iter()
            .map(|entry| build_model_info(&dir, entry))
            .collect()
    }

    /// Verifies that the requested model is allowlisted and present on disk before spawning `rembg`.
    pub fn ensure_model_installed(&self, model_id: &str) -> Result<PathBuf> {
        let entry = find_model_entry(model_id).ok_or_else(|| {
            MelcoraError::InvalidInput(format!("Unsupported Background Remover model: {model_id}"))
        })?;
        let path = self.directory().join(entry.file_name);
        if installed_model_size(&path).is_some() {
            return Ok(path);
        }
        Err(MelcoraError::InvalidInput(format!(
            "Model '{model_id}' is not downloaded yet. Download it from the Models tab before running background removal."
        )))
    }

    /// Downloads an allowlisted model atomically with progress reporting and cancellation.
    pub async fn download_model(
        &self,
        model_id: &str,
        on_progress: Arc<dyn Fn(BgModelProgress) + Send + Sync>,
        token: CancellationToken,
    ) -> Result<BgModelInfo> {
        let entry = find_model_entry(model_id)
            .ok_or_else(|| MelcoraError::InvalidInput(format!("Unknown model: {model_id}")))?;
        if !allowed_model_url(entry.download_url) {
            return Err(MelcoraError::InvalidInput(format!(
                "Disallowed model download URL for {model_id}"
            )));
        }
        let _guard = BusyModelGuard::acquire(Arc::clone(&self.busy), model_id)?;
        let dir = self.directory();
        tokio::fs::create_dir_all(&dir).await.map_err(|err| {
            MelcoraError::InvalidInput(format!(
                "Failed to create models folder '{}': {err}",
                dir.display()
            ))
        })?;

        let target = dir.join(entry.file_name);
        let temp_path = dir.join(format!(
            "{}.tmp-{}",
            entry.file_name,
            Uuid::new_v4().simple()
        ));
        let mut temp_guard = TempFileGuard::new(temp_path.clone());

        let client = self.client.as_ref().ok_or_else(|| {
            MelcoraError::InvalidInput("HTTP client is unavailable for model download".to_owned())
        })?;

        let mut response = tokio::select! {
            biased;
            () = token.cancelled() => return Err(MelcoraError::Cancelled),
            res = client.get(entry.download_url).send() => {
                res.map_err(|err| MelcoraError::InvalidInput(format!("Failed to download model '{model_id}': {err}")))?
            }
        };
        if !response.status().is_success() {
            return Err(MelcoraError::InvalidInput(format!(
                "Model download failed for '{model_id}' (HTTP {})",
                response.status()
            )));
        }
        let content_length = response.content_length();
        if content_length.is_some_and(|len| len > MAX_MODEL_BYTES) {
            return Err(MelcoraError::InvalidInput(format!(
                "Model '{model_id}' exceeds maximum allowed size"
            )));
        }
        let total_bytes = content_length.unwrap_or(entry.estimated_size_bytes);
        let downloaded = stream_response_to_file(
            &mut response,
            &temp_path,
            model_id,
            total_bytes,
            &on_progress,
            &token,
        )
        .await?;

        if downloaded < MIN_MODEL_BYTES {
            return Err(MelcoraError::InvalidInput(format!(
                "Downloaded model '{model_id}' is unexpectedly small ({downloaded} bytes)"
            )));
        }
        if let Some(expected) = content_length
            && downloaded != expected
        {
            return Err(MelcoraError::InvalidInput(format!(
                "Downloaded model '{model_id}' is incomplete ({downloaded} of {expected} bytes)"
            )));
        }

        on_progress(BgModelProgress {
            operation_id: String::new(),
            model_id: model_id.to_owned(),
            phase: "verify".to_owned(),
            downloaded_bytes: downloaded,
            total_bytes: downloaded,
        });

        commit_model_file(&temp_path, &target)?;
        temp_guard.disarm();
        info!(model = model_id, bytes = downloaded, path = %target.display(), "Downloaded Background Remover model");

        on_progress(BgModelProgress {
            operation_id: String::new(),
            model_id: model_id.to_owned(),
            phase: "complete".to_owned(),
            downloaded_bytes: downloaded,
            total_bytes: downloaded,
        });

        Ok(build_model_info(&dir, entry))
    }

    /// Deletes a downloaded model file if it is allowlisted and not currently downloading.
    pub fn delete_model(&self, model_id: &str) -> Result<()> {
        let entry = find_model_entry(model_id)
            .ok_or_else(|| MelcoraError::InvalidInput(format!("Unknown model: {model_id}")))?;
        {
            let guard = self.busy.lock().unwrap_or_else(|p| p.into_inner());
            if guard.as_deref() == Some(model_id) {
                return Err(MelcoraError::InvalidInput(format!(
                    "Cannot delete model '{model_id}' while it is downloading"
                )));
            }
        }
        let target = self.directory().join(entry.file_name);
        if target.exists() {
            std::fs::remove_file(&target).map_err(|err| {
                MelcoraError::InvalidInput(format!(
                    "Failed to delete model '{}': {err}",
                    target.display()
                ))
            })?;
            info!(model = model_id, path = %target.display(), "Deleted Background Remover model");
        }
        Ok(())
    }
}

async fn stream_response_to_file(
    response: &mut reqwest::Response,
    temp_path: &Path,
    model_id: &str,
    total_bytes: u64,
    on_progress: &Arc<dyn Fn(BgModelProgress) + Send + Sync>,
    token: &CancellationToken,
) -> Result<u64> {
    let mut file = tokio::fs::File::create(temp_path).await?;
    let mut downloaded = 0_u64;
    let mut last_report = Instant::now() - PROGRESS_THROTTLE;
    loop {
        let chunk = tokio::select! {
            biased;
            () = token.cancelled() => return Err(MelcoraError::Cancelled),
            res = response.chunk() => {
                res.map_err(|err| MelcoraError::InvalidInput(format!("Model download interrupted: {err}")))?
            }
        };
        let Some(chunk) = chunk else {
            break;
        };
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_MODEL_BYTES {
            return Err(MelcoraError::InvalidInput(format!(
                "Model '{model_id}' exceeded maximum allowed size"
            )));
        }
        file.write_all(&chunk).await?;
        if last_report.elapsed() >= PROGRESS_THROTTLE {
            on_progress(BgModelProgress {
                operation_id: String::new(),
                model_id: model_id.to_owned(),
                phase: "download".to_owned(),
                downloaded_bytes: downloaded,
                total_bytes: total_bytes.max(downloaded),
            });
            last_report = Instant::now();
        }
    }
    file.sync_all().await?;
    Ok(downloaded)
}

fn commit_model_file(temp_path: &Path, target: &Path) -> Result<()> {
    std::fs::rename(temp_path, target).map_err(|err| {
        MelcoraError::InvalidInput(format!(
            "Failed to finalize model file '{}': {err}",
            target.display()
        ))
    })
}

fn installed_model_size(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .filter(|meta| meta.is_file() && meta.len() >= MIN_MODEL_BYTES)
        .map(|meta| meta.len())
}

fn build_model_info(dir: &Path, entry: &ModelCatalogEntry) -> BgModelInfo {
    let path = dir.join(entry.file_name);
    let size_bytes = installed_model_size(&path);
    BgModelInfo {
        id: entry.id.to_owned(),
        file_name: entry.file_name.to_owned(),
        category: entry.category.to_owned(),
        estimated_size_bytes: entry.estimated_size_bytes,
        downloaded: size_bytes.is_some(),
        size_bytes,
        local_path: path.display().to_string(),
    }
}

struct BusyModelGuard {
    busy: Arc<Mutex<Option<String>>>,
}

impl BusyModelGuard {
    fn acquire(busy: Arc<Mutex<Option<String>>>, model_id: &str) -> Result<Self> {
        {
            let mut guard = busy.lock().unwrap_or_else(|p| p.into_inner());
            if guard.is_some() {
                return Err(MelcoraError::InvalidInput(
                    "Another model download is already in progress".to_owned(),
                ));
            }
            *guard = Some(model_id.to_owned());
        }
        Ok(Self { busy })
    }
}

impl Drop for BusyModelGuard {
    fn drop(&mut self) {
        *self.busy.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PortablePaths;

    #[test]
    fn catalog_urls_are_strictly_allowlisted() {
        for entry in MODEL_CATALOG {
            assert!(
                allowed_model_url(entry.download_url),
                "Expected allowlisted URL for {}",
                entry.id
            );
        }
        for bad in [
            "http://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx",
            "https://evil.example/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx",
            "https://github.com/danielgatis/rembg/releases/download/v1.0.0/u2net.onnx",
            "https://github.com/danielgatis/rembg/releases/download/v0.0.0/sub/u2net.onnx",
            "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.zip",
            "https://user@github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx",
        ] {
            assert!(!allowed_model_url(bad), "Should reject {bad}");
        }
    }

    #[test]
    fn model_file_path_rejects_traversal_and_unknown_ids()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let paths = PortablePaths::from_base_dir(tmp.path());
        assert!(model_file_path(&paths, "../u2net").is_err());
        assert!(model_file_path(&paths, "unknown-model").is_err());
        let resolved = model_file_path(&paths, "birefnet-general-lite")?;
        assert_eq!(
            resolved,
            tmp.path()
                .join("models")
                .join("background-remover")
                .join("birefnet-general-lite.onnx")
        );
        Ok(())
    }

    #[test]
    fn ensure_and_delete_detect_valid_models() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let tmp = tempfile::tempdir()?;
        let paths: Arc<dyn AppPaths> = Arc::new(PortablePaths::from_base_dir(tmp.path()));
        let manager = BgModelManager::new(Arc::clone(&paths));
        assert!(manager.ensure_model_installed("u2netp").is_err());

        let dir = manager.directory();
        std::fs::create_dir_all(&dir)?;
        let model_path = dir.join("u2netp.onnx");
        // Tiny stub below MIN_MODEL_BYTES must not count as installed.
        std::fs::write(&model_path, vec![0_u8; 512])?;
        assert!(manager.ensure_model_installed("u2netp").is_err());

        // Valid-size dummy file passes check and can be deleted.
        std::fs::write(&model_path, vec![1_u8; (MIN_MODEL_BYTES + 64) as usize])?;
        assert_eq!(manager.ensure_model_installed("u2netp")?, model_path);
        let listed = manager.list_models();
        let entry = listed.iter().find(|m| m.id == "u2netp");
        assert!(entry.is_some_and(|m| m.downloaded));

        manager.delete_model("u2netp")?;
        assert!(!model_path.exists());
        Ok(())
    }
}
