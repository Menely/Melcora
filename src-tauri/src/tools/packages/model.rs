//! Release manifest contract and tool settings DTOs.
use serde::{Deserialize, Serialize};
/// Description of a published package in the trusted manifest.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ToolPackage {
    /// Tool identifier.
    pub id: String,
    /// Target OS and architecture.
    pub platform: String,
    /// Tool version.
    pub version: String,
    /// URL of our own Release asset.
    pub url: String,
    /// SHA-256 checksum of the archive.
    pub sha256: String,
    /// ZIP archive size in bytes.
    pub size: u64,
    /// Required files relative to the tool root.
    pub files: Vec<String>,
    /// License identifier.
    pub license: String,
}
#[derive(Deserialize)]
pub(super) struct Manifest {
    pub(super) schema_version: u32,
    pub(super) repository: String,
    pub(super) generated_at: String,
    pub(super) packages: Vec<ToolPackage>,
}
/// Status of a single tool for settings UI.
#[derive(Serialize)]
pub struct ToolPackageStatus {
    /// Identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Version from the last manager installation.
    pub installed_version: Option<String>,
    /// Available version for the current platform.
    pub available_version: Option<String>,
    /// Whether tool files are detected on disk.
    pub installed: bool,
    /// Whether a published package is available.
    pub available: bool,
    /// Tool directory path.
    pub path: String,
    /// Download size in bytes.
    pub size: Option<u64>,
    /// Package license.
    pub license: Option<String>,
}
/// Tool catalog and update channel status.
#[derive(Serialize)]
pub struct ToolPackagesCatalog {
    /// Current process platform.
    pub platform: String,
    /// Directory for installed tools.
    pub tools_directory: String,
    /// Manifest publication timestamp.
    pub generated_at: Option<String>,
    /// Tools.
    pub packages: Vec<ToolPackageStatus>,
    /// Reason the remote catalog is unavailable.
    pub warning: Option<String>,
    /// Tool currently being installed in another window.
    pub busy_id: Option<String>,
}
/// Installation progress addressed to the calling window.
#[derive(Clone, Serialize)]
pub struct ToolPackageProgress {
    /// Run identifier added at the IPC boundary to filter stale events.
    pub operation_id: String,
    /// Tool identifier.
    pub id: String,
    /// Phase: download, verify, install, or complete.
    pub phase: String,
    /// Bytes downloaded so far.
    pub downloaded: u64,
    /// Total package size.
    pub total: u64,
}
