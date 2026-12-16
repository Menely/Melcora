//! Trusted tool package catalog and transactional installation.
mod archive;
mod model;
use crate::process::{ProcessRequest, ProcessRunner};
use crate::tools::PortableToolLocator;
use model::Manifest;
pub use model::{ToolPackage, ToolPackageProgress, ToolPackageStatus, ToolPackagesCatalog};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use tracing::warn;

const MANIFEST_URL: &str =
    "https://github.com/Menely/Melcora/releases/download/tools/manifest.json";
const REGISTRY_FILE_NAME: &str = "packages.json";
const MAX_PACKAGE_BYTES: u64 = 2 * 1024 * 1024 * 1024 - 1;
const TOOLS: [(&str, &str); 11] = [
    ("ffmpeg", "FFmpeg and ffprobe"),
    ("mkvmerge", "MKVToolNix"),
    ("imagemagick", "ImageMagick"),
    ("yt-dlp", "yt-dlp"),
    ("deno", "Deno"),
    ("qaac", "QAAC / refalac"),
    ("mediainfo", "MediaInfo"),
    ("qpdf", "QPDF"),
    ("exiftool", "ExifTool"),
    ("libreoffice", "LibreOffice"),
    ("rembg", "rembg CLI"),
];

/// Shared registry of installed tools in `tools/packages.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct InstalledPackagesRegistry {
    #[serde(default = "default_registry_schema_version")]
    schema_version: u32,
    #[serde(default)]
    packages: BTreeMap<String, InstalledPackageRecord>,
}

impl Default for InstalledPackagesRegistry {
    fn default() -> Self {
        Self {
            schema_version: 1,
            packages: BTreeMap::new(),
        }
    }
}

const fn default_registry_schema_version() -> u32 {
    1
}

/// Record for a single installed package in `tools/packages.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct InstalledPackageRecord {
    id: String,
    platform: String,
    version: String,
    #[serde(default)]
    source_url: String,
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    license: String,
    #[serde(default)]
    updated_at: String,
}

/// Package download service. State is owned by AppState.
pub struct ToolPackageManager {
    root: PathBuf,
    client: Option<reqwest::Client>,
    busy: Arc<Mutex<Option<String>>>,
}
fn platform() -> String {
    format!(
        "{}-{}",
        match std::env::consts::OS {
            "windows" => "windows",
            "macos" => "macos",
            "linux" => "linux",
            other => other,
        },
        match std::env::consts::ARCH {
            "x86_64" => "x64",
            "aarch64" => "arm64",
            other => other,
        }
    )
}
fn allowed_asset_url(value: &str) -> bool {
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
        && url
            .path()
            .starts_with("/Menely/Melcora/releases/download/tools/")
        && url
            .path_segments()
            .is_some_and(|segments| segments.count() == 6)
}
fn validate_package(package: &ToolPackage) -> Result<(), String> {
    if !TOOLS.iter().any(|(id, _)| *id == package.id)
        || !allowed_asset_url(&package.url)
        || package.size == 0
        || package.size > MAX_PACKAGE_BYTES
        || package.files.is_empty()
        || package.files.len() > 100_000
        || package.sha256.len() != 64
        || !package.sha256.bytes().all(|c| c.is_ascii_hexdigit())
        || package.version.is_empty()
        || package.version.len() > 128
    {
        return Err("Package contains invalid manifest fields".to_owned());
    }
    for file in &package.files {
        archive::validate_path(file)?;
    }
    Ok(())
}
impl ToolPackageManager {
    /// Creates the service with a portable data directory and a restricted HTTP client.
    pub fn new(root: PathBuf) -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Melcora-tool-manager")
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
                    attempt.error("Forbidden tool download redirect")
                } else {
                    attempt.follow()
                }
            }))
            .build();
        let client = match client {
            Ok(client) => Some(client),
            Err(error) => {
                warn!(%error, "Failed to create package HTTP client; downloads will be unavailable");
                None
            }
        };
        Self {
            root,
            client,
            busy: Arc::new(Mutex::new(None)),
        }
    }
    async fn manifest(&self, token: &CancellationToken) -> Result<Manifest, String> {
        let mut response = tokio::select! { _ = token.cancelled() => return Err("Download cancelled".to_owned()), result = self.client.as_ref().ok_or("Package HTTP client unavailable")?.get(MANIFEST_URL).send() => result.map_err(|e| format!("Failed to fetch tool catalog: {e}"))? };
        if !response.status().is_success() {
            return Err(format!(
                "Tool catalog is not published yet or unavailable (HTTP {})",
                response.status()
            ));
        }
        let mut data = Vec::new();
        loop {
            let chunk = tokio::select! { _ = token.cancelled() => return Err("Download cancelled".to_owned()), result = response.chunk() => result.map_err(|e| format!("Failed to read catalog: {e}"))? };
            let Some(chunk) = chunk else {
                break;
            };
            if data.len() + chunk.len() > 4 * 1024 * 1024 {
                return Err("Tool catalog is too large".to_owned());
            }
            data.extend_from_slice(&chunk);
        }
        let manifest: Manifest =
            serde_json::from_slice(&data).map_err(|e| format!("Invalid tool catalog: {e}"))?;
        if manifest.schema_version != 1 || manifest.repository != "Menely/Melcora" {
            return Err("Unsupported tool catalog".to_owned());
        }
        let mut identities = std::collections::HashSet::new();
        for package in &manifest.packages {
            validate_package(package)?;
            if !identities.insert((&package.id, &package.platform)) {
                return Err("Duplicate package in catalog".to_owned());
            }
        }
        Ok(manifest)
    }
    /// Fetches the catalog; absence of an initial Release does not hide local tools.
    pub async fn catalog(&self) -> ToolPackagesCatalog {
        let result = self.manifest(&CancellationToken::new()).await;
        let (manifest, warning) = match result {
            Ok(value) => (Some(value), None),
            Err(error) => {
                warn!(%error, "Remote tool catalog is unavailable");
                (None, Some(error))
            }
        };
        let current_platform = platform();
        let registry = read_installed_registry(&self.root).await;
        let mut packages = Vec::new();
        for (id, name) in TOOLS {
            let dir = self.root.join(id);
            let installed = primary_candidates(id)
                .iter()
                .any(|file| dir.join(file).is_file());
            let mut installed_version = if installed {
                registry
                    .packages
                    .get(id)
                    .map(|record| record.version.clone())
            } else {
                None
            };
            if installed && installed_version.is_none() {
                installed_version = read_legacy_receipt_version(&dir).await;
            }
            let available = manifest.as_ref().and_then(|m| {
                m.packages
                    .iter()
                    .find(|p| p.id == id && p.platform == current_platform)
            });
            packages.push(ToolPackageStatus {
                id: id.to_owned(),
                name: name.to_owned(),
                installed_version,
                available_version: available.map(|p| p.version.clone()),
                installed,
                available: available.is_some(),
                path: dir.display().to_string(),
                size: available.map(|p| p.size),
                license: available.map(|p| p.license.clone()),
            });
        }
        ToolPackagesCatalog {
            platform: current_platform,
            tools_directory: self.root.display().to_string(),
            generated_at: manifest.map(|m| m.generated_at),
            packages,
            warning,
            busy_id: self.busy.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        }
    }
    /// Downloads and installs a package with SHA-256 verification and directory rollback.
    pub async fn install(
        &self,
        id: &str,
        token: CancellationToken,
        progress: Arc<dyn Fn(ToolPackageProgress) + Send + Sync>,
        locator: &PortableToolLocator,
        runner: &dyn ProcessRunner,
    ) -> Result<(), String> {
        if !TOOLS.iter().any(|(known, _)| *known == id) {
            return Err("Unknown tool".to_owned());
        }
        let _busy = BusyGuard::acquire(self.busy.clone(), id)?;
        let manifest = self.manifest(&token).await?;
        let package = manifest
            .packages
            .into_iter()
            .find(|p| p.id == id && p.platform == platform())
            .ok_or("Package for this platform is not published yet")?;
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(|e| format!("Tools directory is unavailable: {e}"))?;
        let working = self.root.join(format!(".install-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir(&working)
            .await
            .map_err(|e| format!("Failed to create working directory: {e}"))?;
        let _cleanup = StagingGuard(working.clone());
        let archive = working.join("package.zip");
        self.download(&package, &archive, &token, &progress).await?;
        progress(ToolPackageProgress {
            operation_id: String::new(),
            id: id.to_owned(),
            phase: "verify".to_owned(),
            downloaded: package.size,
            total: package.size,
        });
        let staging = working.join("new");
        let extracted = staging.clone();
        let required = package.files.clone();
        tokio::task::spawn_blocking(move || archive::unpack(&archive, &extracted, &required))
            .await
            .map_err(|e| format!("Unpack task failed: {e}"))??;
        if token.is_cancelled() {
            return Err("Installation cancelled".to_owned());
        }
        if id == "qaac" {
            let current = self.root.join(id);
            let destination = staging.clone();
            tokio::task::spawn_blocking(move || preserve_qaac_runtime(&current, &destination))
                .await
                .map_err(|error| error.to_string())??;
        }
        smoke_test(&staging, id, runner, token.clone()).await?;
        progress(ToolPackageProgress {
            operation_id: String::new(),
            id: id.to_owned(),
            phase: "install".to_owned(),
            downloaded: package.size,
            total: package.size,
        });
        let target = self.root.join(id);
        let backup = self
            .root
            .join(format!(".previous-{}-{}", id, uuid::Uuid::new_v4()));
        tokio::task::spawn_blocking(move || commit(&staging, &target, &backup))
            .await
            .map_err(|e| format!("Package commit failed: {e}"))??;
        record_installed_package(&self.root, &package).await?;
        locator.invalidate_cache();
        progress(ToolPackageProgress {
            operation_id: String::new(),
            id: id.to_owned(),
            phase: "complete".to_owned(),
            downloaded: package.size,
            total: package.size,
        });
        Ok(())
    }
    async fn download(
        &self,
        package: &ToolPackage,
        archive: &Path,
        token: &CancellationToken,
        progress: &Arc<dyn Fn(ToolPackageProgress) + Send + Sync>,
    ) -> Result<(), String> {
        let mut response = tokio::select! { _ = token.cancelled() => return Err("Download cancelled".to_owned()), result = self.client.as_ref().ok_or("Package HTTP client unavailable")?.get(&package.url).send() => result.map_err(|e| format!("Failed to download package: {e}"))? };
        if !response.status().is_success() {
            return Err(format!(
                "Package download failed: HTTP {}",
                response.status()
            ));
        }
        if response
            .content_length()
            .is_some_and(|length| length != package.size)
        {
            return Err("Response size does not match manifest".to_owned());
        }
        let mut output = tokio::fs::File::create(archive)
            .await
            .map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut downloaded = 0;
        let mut reported_at = std::time::Instant::now() - Duration::from_secs(1);
        loop {
            let chunk = tokio::select! { _ = token.cancelled() => return Err("Download cancelled".to_owned()), result = response.chunk() => result.map_err(|e| format!("Download interrupted: {e}"))? };
            let Some(chunk) = chunk else {
                break;
            };
            downloaded += chunk.len() as u64;
            if downloaded > package.size {
                return Err("Package exceeds declared size".to_owned());
            }
            hasher.update(&chunk);
            output.write_all(&chunk).await.map_err(|e| e.to_string())?;
            if reported_at.elapsed() >= Duration::from_millis(150) || downloaded == package.size {
                progress(ToolPackageProgress {
                    operation_id: String::new(),
                    id: package.id.clone(),
                    phase: "download".to_owned(),
                    downloaded,
                    total: package.size,
                });
                reported_at = std::time::Instant::now();
            }
        }
        output.sync_all().await.map_err(|e| e.to_string())?;
        if downloaded != package.size
            || !format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(&package.sha256)
        {
            return Err("Package corrupted: size or SHA-256 mismatch".to_owned());
        }
        Ok(())
    }
}
fn primary_candidates(id: &str) -> Vec<String> {
    let names: &[&str] = match id {
        "ffmpeg" => &["m-ffmpeg", "a-ffmpeg", "ffmpeg"],
        "mkvmerge" => &["mkvmerge"],
        "imagemagick" => &["magick"],
        "yt-dlp" => &["yt-dlp"],
        "deno" => &["deno"],
        "qaac" => &["qaac64"],
        "qpdf" => &["qpdf", "bin/qpdf"],
        "exiftool" => &["exiftool"],
        "libreoffice" => &["program/soffice"],
        "rembg" => &["rembg"],
        "mediainfo" => {
            return vec![
                "MediaInfo.dll".to_owned(),
                "libmediainfo.so".to_owned(),
                "libmediainfo.so.0".to_owned(),
                "libmediainfo.dylib".to_owned(),
                "libmediainfo.0.dylib".to_owned(),
            ];
        }
        _ => &[],
    };
    names
        .iter()
        .map(|name| {
            if cfg!(windows) {
                format!("{name}.exe")
            } else {
                (*name).to_owned()
            }
        })
        .collect()
}
fn commit(staging: &Path, target: &Path, backup: &Path) -> Result<(), String> {
    let previous = target.exists();
    if previous {
        std::fs::rename(target, backup)
            .map_err(|e| format!("Failed to preserve previous package; it may be in use: {e}"))?;
    }
    if let Err(error) = std::fs::rename(staging, target) {
        if previous && let Err(rollback) = std::fs::rename(backup, target) {
            return Err(format!(
                "Failed to install package: {error}; rollback failed: {rollback}. Previous version kept at: {}",
                backup.display()
            ));
        }
        return Err(format!("Failed to install package: {error}"));
    }
    if previous && let Err(error) = std::fs::remove_dir_all(backup) {
        warn!(%error, path = %backup.display(), "Failed to remove previous tool version");
    }
    Ok(())
}

async fn read_installed_registry(root: &Path) -> InstalledPackagesRegistry {
    let path = root.join(REGISTRY_FILE_NAME);
    match tokio::fs::read(&path).await {
        Ok(bytes) => match serde_json::from_slice::<InstalledPackagesRegistry>(&bytes) {
            Ok(registry) => registry,
            Err(error) => {
                warn!(%error, path = %path.display(), "Failed to parse shared installed tools registry");
                InstalledPackagesRegistry::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            InstalledPackagesRegistry::default()
        }
        Err(error) => {
            warn!(%error, path = %path.display(), "Failed to read shared installed tools registry");
            InstalledPackagesRegistry::default()
        }
    }
}

async fn read_legacy_receipt_version(dir: &Path) -> Option<String> {
    let legacy_path = dir.join(".melcora-package.json");
    match tokio::fs::read(&legacy_path).await {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|value| {
                value
                    .get("version")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
            }),
        Err(_) => None,
    }
}

async fn record_installed_package(root: &Path, package: &ToolPackage) -> Result<(), String> {
    let mut registry = read_installed_registry(root).await;
    registry.schema_version = 1;
    registry.packages.insert(
        package.id.clone(),
        InstalledPackageRecord {
            id: package.id.clone(),
            platform: package.platform.clone(),
            version: package.version.clone(),
            source_url: package.url.clone(),
            sha256: package.sha256.clone(),
            license: package.license.clone(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        },
    );
    let payload = serde_json::to_vec_pretty(&registry).map_err(|e| e.to_string())?;
    let staging = root.join(format!(".packages-{}.json.tmp", uuid::Uuid::new_v4()));
    tokio::fs::write(&staging, payload)
        .await
        .map_err(|e| format!("Failed to write temporary tools registry: {e}"))?;
    let final_path = root.join(REGISTRY_FILE_NAME);
    if let Err(error) = tokio::fs::rename(&staging, &final_path).await {
        let _ = tokio::fs::remove_file(&staging).await;
        return Err(format!("Failed to update tools registry: {error}"));
    }
    Ok(())
}
async fn smoke_test(
    staging: &Path,
    id: &str,
    runner: &dyn ProcessRunner,
    token: CancellationToken,
) -> Result<(), String> {
    if id == "mediainfo" {
        let library = primary_candidates(id)
            .into_iter()
            .map(|name| staging.join(name))
            .find(|path| path.is_file())
            .ok_or("MediaInfo library is missing from package")?;
        let input = staging
            .parent()
            .ok_or("Failed to determine smoke-test working directory")?
            .join("mediainfo-check.wav");
        let mut wave = Vec::new();
        wave.extend_from_slice(b"RIFF");
        wave.extend_from_slice(&996_u32.to_le_bytes());
        wave.extend_from_slice(b"WAVEfmt ");
        wave.extend_from_slice(&16_u32.to_le_bytes());
        wave.extend_from_slice(&1_u16.to_le_bytes());
        wave.extend_from_slice(&1_u16.to_le_bytes());
        wave.extend_from_slice(&48000_u32.to_le_bytes());
        wave.extend_from_slice(&96000_u32.to_le_bytes());
        wave.extend_from_slice(&2_u16.to_le_bytes());
        wave.extend_from_slice(&16_u16.to_le_bytes());
        wave.extend_from_slice(b"data");
        wave.extend_from_slice(&960_u32.to_le_bytes());
        wave.resize(1004, 0);
        tokio::fs::write(&input, wave)
            .await
            .map_err(|error| error.to_string())?;
        // Loading the DLL and checking its architecture and exports run in a child
        // process so a native library failure does not crash the UI process.
        let mut request = ProcessRequest::new(
            std::env::current_exe().map_err(|error| error.to_string())?,
            vec![
                "--melcora-mediainfo-helper".to_owned(),
                library.to_string_lossy().into_owned(),
                input.to_string_lossy().into_owned(),
            ],
        );
        request.timeout = Some(Duration::from_secs(30));
        let output = runner
            .run_structured(request, token)
            .await
            .map_err(|error| format!("Failed to verify MediaInfo library: {error}"))?;
        if !output.is_success() || !output.standard_output.contains("PCM") {
            return Err(format!(
                "MediaInfo library failed PCM verification: {}",
                output.standard_error
            ));
        }
        return Ok(());
    }
    let executable = primary_candidates(id)
        .into_iter()
        .map(|name| staging.join(name))
        .find(|path| path.is_file())
        .ok_or("Executable not found in package")?;
    let arguments: Vec<String> = match id {
        "ffmpeg" | "imagemagick" => vec!["-version".to_owned()],
        "exiftool" => vec!["-ver".to_owned()],
        // Invoke `p --help` so PyInstaller verifies batch and ML runtime imports.
        "rembg" => vec!["p".to_owned(), "--help".to_owned()],
        "qaac"
            if staging
                .join("QTfiles64")
                .join("CoreAudioToolbox.dll")
                .is_file() =>
        {
            vec!["--check".to_owned()]
        }
        _ => vec!["--version".to_owned()],
    };
    let mut request = ProcessRequest::new(executable, arguments);
    request.timeout = Some(Duration::from_secs(if id == "rembg" { 60 } else { 30 }));
    let output = runner
        .run(request, token, None)
        .await
        .map_err(|error| format!("Failed to run tool smoke test: {error}"))?;
    if !output.is_success() {
        return Err(format!(
            "Tool verification failed: {}",
            output.standard_error
        ));
    }
    Ok(())
}
fn preserve_qaac_runtime(current: &Path, staging: &Path) -> Result<(), String> {
    fn copy_tree(source: &Path, target: &Path) -> Result<(), String> {
        let metadata = std::fs::symlink_metadata(source).map_err(|e| e.to_string())?;
        if metadata.file_type().is_symlink() {
            return Err("Symlinks in local QAAC runtime are not supported".to_owned());
        }
        if metadata.is_dir() {
            std::fs::create_dir_all(target).map_err(|e| e.to_string())?;
            for entry in std::fs::read_dir(source).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                copy_tree(&entry.path(), &target.join(entry.file_name()))?;
            }
        } else if metadata.is_file() {
            std::fs::copy(source, target).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    if staging
        .join("QTfiles64")
        .join("CoreAudioToolbox.dll")
        .is_file()
    {
        return Ok(());
    }
    let runtime = current.join("QTfiles64");
    if runtime.exists() {
        copy_tree(&runtime, &staging.join("QTfiles64"))?;
    }
    if current.is_dir() {
        for entry in std::fs::read_dir(current).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
                && !staging.join(entry.file_name()).exists()
            {
                copy_tree(&entry.path(), &staging.join(entry.file_name()))?;
            }
        }
    }
    Ok(())
}
struct BusyGuard(Arc<Mutex<Option<String>>>);
impl BusyGuard {
    fn acquire(busy: Arc<Mutex<Option<String>>>, id: &str) -> Result<Self, String> {
        {
            let mut value = busy.lock().unwrap_or_else(|p| p.into_inner());
            if value.is_some() {
                return Err("An installation is already in progress".to_owned());
            }
            *value = Some(id.to_owned());
        }
        Ok(Self(busy))
    }
}
impl Drop for BusyGuard {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}
struct StagingGuard(PathBuf);
impl Drop for StagingGuard {
    fn drop(&mut self) {
        let directory = self.0.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(error) = std::fs::remove_dir_all(&directory) {
                warn!(%error, path = %directory.display(), "Failed to remove temporary installation directory");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_own_release_assets_are_allowed() {
        assert!(allowed_asset_url(
            "https://github.com/Menely/Melcora/releases/download/tools/ffmpeg.zip"
        ));
        for url in [
            "https://evil.test/Menely/Melcora/releases/download/tools/a.zip",
            "https://github.com/other/repo/releases/download/tools/a.zip",
            "https://github.com/Menely/Melcora/releases/download/tools/a/b.zip",
            "http://github.com/Menely/Melcora/releases/download/tools/a.zip",
            "https://user@github.com/Menely/Melcora/releases/download/tools/a.zip",
        ] {
            assert!(!allowed_asset_url(url));
        }
    }
    struct ProbeRunner {
        valid: bool,
        calls: Mutex<Vec<ProcessRequest>>,
    }
    #[async_trait::async_trait]
    impl ProcessRunner for ProbeRunner {
        async fn run(
            &self,
            request: ProcessRequest,
            _token: CancellationToken,
            _output: Option<crate::process::OutputCallback>,
        ) -> crate::Result<crate::process::ProcessOutput> {
            self.calls
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(request);
            Ok(crate::process::ProcessOutput {
                exit_code: 0,
                standard_output: if self.valid {
                    "PCM".to_owned()
                } else {
                    String::new()
                },
                standard_error: String::new(),
                is_output_truncated: false,
            })
        }
    }
    #[tokio::test]
    async fn mediainfo_package_is_checked_in_isolated_helper()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let stage = root.path().join("new");
        std::fs::create_dir(&stage)?;
        std::fs::write(stage.join("MediaInfo.dll"), b"mock library")?;
        let runner = ProbeRunner {
            valid: true,
            calls: Mutex::new(Vec::new()),
        };
        smoke_test(&stage, "mediainfo", &runner, CancellationToken::new()).await?;
        let calls = runner.calls.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].arguments[0], "--melcora-mediainfo-helper");
        assert!(Path::new(&calls[0].arguments[1]).is_absolute());
        assert!(root.path().join("mediainfo-check.wav").is_file());
        Ok(())
    }
    #[tokio::test]
    async fn empty_mediainfo_report_rejects_package() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let stage = root.path().join("new");
        std::fs::create_dir(&stage)?;
        std::fs::write(stage.join("MediaInfo.dll"), b"mock library")?;
        let runner = ProbeRunner {
            valid: false,
            calls: Mutex::new(Vec::new()),
        };
        assert!(
            smoke_test(&stage, "mediainfo", &runner, CancellationToken::new())
                .await
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn failed_install_restores_previous_directory() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let target = root.path().join("tool");
        std::fs::create_dir(&target)?;
        std::fs::write(target.join("old"), b"previous")?;
        assert!(
            commit(
                &root.path().join("missing"),
                &target,
                &root.path().join("backup")
            )
            .is_err()
        );
        assert_eq!(std::fs::read(target.join("old"))?, b"previous");
        Ok(())
    }
    #[tokio::test]
    async fn installed_registry_stores_all_packages_in_single_json()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let make_pkg = |id: &str, version: &str| ToolPackage {
            id: id.to_owned(),
            platform: "windows-x64".to_owned(),
            version: version.to_owned(),
            url: format!("https://github.com/Menely/Melcora/releases/download/tools/{id}.zip"),
            sha256: "a".repeat(64),
            size: 128,
            files: vec![format!("{id}.exe")],
            license: "MIT".to_owned(),
        };
        record_installed_package(root.path(), &make_pkg("deno", "2.1.0")).await?;
        record_installed_package(root.path(), &make_pkg("yt-dlp", "2026.01.01")).await?;
        let registry = read_installed_registry(root.path()).await;
        assert_eq!(registry.packages.len(), 2);
        assert_eq!(registry.packages["deno"].version, "2.1.0");
        assert_eq!(registry.packages["yt-dlp"].version, "2026.01.01");
        assert!(root.path().join(REGISTRY_FILE_NAME).is_file());
        assert!(
            !root
                .path()
                .join("deno")
                .join(".melcora-package.json")
                .exists()
        );
        Ok(())
    }
}
