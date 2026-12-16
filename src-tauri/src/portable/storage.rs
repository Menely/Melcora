//! Actual storage directories and application portability boundaries.

use crate::portable::{AppPaths, PortablePaths};
use serde::Serialize;
use std::path::Path;
use tauri::{AppHandle, Manager};

/// Snapshot of data locations and possible external accesses.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    /// Reasons for falling back to user directories, if a fallback occurred.
    pub notices: Vec<String>,
    /// Application-managed paths and external storage areas.
    pub entries: Vec<StorageEntry>,
}

/// Description of a single storage target without promising directory existence.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageEntry {
    /// Stable row identifier.
    pub id: String,
    /// Target title.
    pub title: String,
    /// Known actual path, if determinable.
    pub path: Option<String>,
    /// Directory that can be opened with the existing shell command.
    pub open_path: Option<String>,
    /// Control level: application, runtime, or external read.
    pub control: StorageControl,
    /// Explanation of write conditions and path purpose.
    pub description: String,
}

/// Boundary of responsibility for a path or potential accesses to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StorageControl {
    /// Path is explicitly specified by application code.
    Application,
    /// Possible writes are managed by the runtime or OS.
    RuntimeManaged,
    /// External source is read only upon explicit user action.
    ExternalRead,
}

/// Builds a storage report without creating or moving any directories.
pub fn build_storage_report(
    paths: &PortablePaths,
    tools_root: Option<&Path>,
    app: &AppHandle,
) -> StorageReport {
    let executable = std::env::current_exe()
        .map_err(|error| {
            tracing::warn!(%error, "Failed to resolve executable path for storage report");
        })
        .ok();
    let mut report = report_paths(
        paths,
        tools_root,
        executable.as_deref().and_then(Path::parent),
    );
    for (id, title, result) in [
        (
            "runtime-data",
            "System application data directory",
            app.path().app_data_dir(),
        ),
        (
            "runtime-cache",
            "System application cache",
            app.path().app_cache_dir(),
        ),
        (
            "runtime-config",
            "System configuration directory",
            app.path().config_dir(),
        ),
    ] {
        match result {
            Ok(path) => report.entries.push(entry(id, title, Some(&path), StorageControl::RuntimeManaged,
                "Tauri system reference path. Its presence in the report does not mean Melcora writes files here; WebKitGTK, WKWebView, and the OS may use their own locations.")),
            Err(error) => {
                tracing::warn!(%error, category = id, "Failed to resolve system directory for storage report");
                report.entries.push(entry(id, title, None, StorageControl::RuntimeManaged,
                    "The system did not provide a path. Locations of any writes are determined by the runtime."));
            }
        }
    }
    report
}

fn report_paths(
    paths: &PortablePaths,
    tools_root: Option<&Path>,
    exe_dir: Option<&Path>,
) -> StorageReport {
    let data = paths.data_directory();
    let temp = paths.temp_directory();
    let mut notices = Vec::new();
    if let Some(exe) = exe_dir {
        if data != exe {
            notices.push("Data is stored outside the executable directory: fallback to a writable user directory is active (protected folder, AppImage, or .app bundle). The actual path is shown below.".into());
        }
        if temp != exe.join("temp") {
            notices.push("Temporary files are stored outside temp/ next to the program: a writable user temp or cache directory is being used.".into());
        }
    } else {
        notices.push("Executable directory could not be determined; actual paths cannot be compared against the portable layout.".into());
    }
    let mut entries = vec![
        entry(
            "data",
            "Application data",
            Some(data),
            StorageControl::Application,
            "Settings (settings.json), statistics (statistics.json), encrypted presets (auth_data.json), key (auth_data.key), and imported backdrop (backdrop.*). Critical state files are written atomically.",
        ),
        entry(
            "logs",
            "Logs",
            Some(&paths.logs_directory()),
            StorageControl::Application,
            "app.log and crash.log; logs/ directory relative to the actual data directory.",
        ),
        entry(
            "temp",
            "Temporary files and tool profiles",
            Some(temp),
            StorageControl::Application,
            "Isolated LibreOffice profiles, private .netrc files, yt-dlp-shim, and intermediate operation artifacts. Active operations are protected from general cleanup.",
        ),
        entry(
            "process",
            "Child process working directories",
            Some(&temp.join("process")),
            StorageControl::Application,
            "Each launch gets a unique subdirectory. TMP, TEMP, TMPDIR, and MAGICK_TEMPORARY_PATH point to it for the child tool only; the directory is deleted once the process tree exits.",
        ),
        entry(
            "cache",
            "Child tool caches",
            Some(&temp.join("cache")),
            StorageControl::Application,
            "XDG_CACHE_HOME is set for child CLIs only. These settings do not modify Melcora's environment or the user profile; third-party tools may follow their own storage rules.",
        ),
        entry(
            "deno-cache",
            "Deno cache",
            Some(&temp.join("cache").join("deno")),
            StorageControl::Application,
            "Child process DENO_DIR: modules and internal cache for yt-dlp's JavaScript runtime.",
        ),
        entry(
            "ytdlp-cache",
            "yt-dlp cache",
            Some(&temp.join("cache").join("yt-dlp")),
            StorageControl::Application,
            "Analysis uses an explicit --cache-dir. Downloads disable caching via --no-cache-dir; user-level yt-dlp config files are ignored.",
        ),
        entry(
            "staging",
            "Outputs and adjacent temporary files",
            None,
            StorageControl::Application,
            "Path depends on the chosen save location. Encoding and extraction write {stem}.tmp-{uuid}.{ext} next to the output for atomic same-volume publication. Cross-filesystem moves stage on the target filesystem.",
        ),
        entry(
            "system-history",
            "System dialogs and recent files",
            None,
            StorageControl::RuntimeManaged,
            "The OS, file manager, and system dialogs may store file-picker history, recent documents, thumbnails, and metadata outside Melcora's directory. The application does not control exact paths or retention.",
        ),
        entry(
            "browser-cookies",
            "Selected browser cookies",
            None,
            StorageControl::ExternalRead,
            "Only when browser cookies are enabled, yt-dlp reads the selected browser profile and may access the system keyring. This is an external source rather than a Melcora data directory; exact profile paths depend on browser and OS.",
        ),
    ];
    for (id, title, filename, description) in [
        (
            "settings",
            "Settings",
            "settings.json",
            "Saved application settings; atomic write via temporary file.",
        ),
        (
            "statistics",
            "Statistics",
            "statistics.json",
            "Tool usage counters and history; atomic write.",
        ),
        (
            "auth-data",
            "Auth presets",
            "auth_data.json",
            "Passwords are stored encrypted; private .netrc files for CLIs are created separately in the temporary directory.",
        ),
        (
            "auth-key",
            "Auth presets key",
            "auth_data.key",
            "Preset decryption key. An unavailable or corrupted key is never automatically replaced during reads.",
        ),
    ] {
        let mut item = entry(
            id,
            title,
            Some(&data.join(filename)),
            StorageControl::Application,
            description,
        );
        item.open_path = Some(data.display().to_string());
        entries.push(item);
    }
    entries.push(entry("backdrop", "Imported backdrop", Some(data), StorageControl::Application,
        "The backdrop.* image is stored in this directory after import. Filename and extension depend on the chosen image; the original file stays at the user-selected path."));
    let default_tools = exe_dir.map(|dir| dir.join("tools"));
    entries.push(entry("tools", "Third-party tools", tools_root.or(default_tools.as_deref()), StorageControl::Application,
        "Shows the discovered tools/ root or the expected tools/ folder next to the executable. If a binary is missing here, lookup continues in system PATH and standard OS directories. External system binaries are never copied automatically."));
    entries.push(entry("models", "AI models", Some(&data.join("models")), StorageControl::Application,
        "Downloaded neural network weights organized by tool (for example, models/background-remover/*.onnx). Models are downloaded separately on demand."));
    #[cfg(target_os = "windows")]
    entries.push(entry("webview", "WebView2 profile", Some(&temp.join("webview")), StorageControl::Application,
        "Profile directory is explicitly passed to all WebView2 windows. Stores web UI data and is excluded from general temp/ cleanup. Runtime records of the installed WebView2 environment and OS may reside outside this profile."));
    #[cfg(not(target_os = "windows"))]
    entries.push(entry("webview", "WebView profile and WebKit system storage", Some(&temp.join("webview")), StorageControl::RuntimeManaged,
        "This path is passed to the window builder, but WebKitGTK and WKWebView may ignore it or store part of their data in system directories. Full profile and cache isolation outside Windows is not guaranteed. System reference paths are listed below; exact WebKit paths are not determined by the application."));
    StorageReport { notices, entries }
}

fn entry(
    id: &str,
    title: &str,
    path: Option<&Path>,
    control: StorageControl,
    description: &str,
) -> StorageEntry {
    StorageEntry {
        id: id.into(),
        title: title.into(),
        path: path.map(|p| p.display().to_string()),
        open_path: path.map(|p| p.display().to_string()),
        control,
        description: description.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_uses_actual_data_and_tools_roots() -> std::io::Result<()> {
        let tmp = tempfile::TempDir::new()?;
        let data = tmp.path().join("fallback-data");
        let exe = tmp.path().join("program");
        let tools = tmp.path().join("discovered-tools");
        let paths = PortablePaths::from_base_dir(&data);
        let report = report_paths(&paths, Some(&tools), Some(&exe));
        assert_eq!(
            report
                .entries
                .iter()
                .find(|e| e.id == "data")
                .and_then(|e| e.path.as_deref()),
            Some(data.to_string_lossy().as_ref())
        );
        assert_eq!(
            report
                .entries
                .iter()
                .find(|e| e.id == "tools")
                .and_then(|e| e.path.as_deref()),
            Some(tools.to_string_lossy().as_ref())
        );
        assert!(!report.notices.is_empty());
        Ok(())
    }

    #[test]
    fn report_keeps_staging_dynamic_and_runtime_uncontrolled() -> std::io::Result<()> {
        let tmp = tempfile::TempDir::new()?;
        let paths = PortablePaths::from_base_dir(tmp.path());
        let report = report_paths(&paths, None, Some(tmp.path()));
        let staging = report.entries.iter().find(|e| e.id == "staging");
        assert!(staging.is_some_and(|e| e.path.is_none() && e.open_path.is_none()));
        assert!(
            report
                .entries
                .iter()
                .any(|e| e.id == "system-history" && e.control == StorageControl::RuntimeManaged)
        );
        assert!(
            report
                .entries
                .iter()
                .any(|e| e.id == "browser-cookies" && e.control == StorageControl::ExternalRead)
        );
        assert!(report.notices.is_empty());
        Ok(())
    }
}
