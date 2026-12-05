//! Tauri commands for filesystem operations, recursive directory scanning,
//! temporary directory cleanup, and revealing paths in the system file manager.

use crate::AppPaths;
use crate::commands::converter::ScannedFileEntry;
use crate::state::AppState;
use crate::{classify_category, format_size, is_supported_converter_file};
use crate::{open_directory, open_file_location};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::State;
use tracing::info;

/// Recursively expands files and folders in a background thread, computing sizes and categories.
#[tauri::command]
pub async fn scan_paths_for_files_cmd(paths: Vec<String>) -> Vec<ScannedFileEntry> {
    tokio::task::spawn_blocking(move || scan_paths_for_files_sync(paths))
        .await
        .unwrap_or_default()
}

fn scan_paths_for_files_sync(paths: Vec<String>) -> Vec<ScannedFileEntry> {
    let mut collected = Vec::new();
    let mut seen_files = HashSet::new();
    let mut visited_dirs = HashSet::new();

    for raw in paths {
        let path = PathBuf::from(&raw);
        collect_path_recursive(&path, &mut seen_files, &mut visited_dirs, &mut collected);
    }

    collected
}

fn collect_path_recursive(
    path: &Path,
    seen_files: &mut HashSet<PathBuf>,
    visited_dirs: &mut HashSet<PathBuf>,
    out: &mut Vec<ScannedFileEntry>,
) {
    if path.is_file() {
        let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !seen_files.insert(key) {
            return;
        }
        push_file_entry(path, out);
    } else if path.is_dir() {
        let dir_key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !visited_dirs.insert(dir_key.clone()) {
            return;
        }
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let child = entry.path();
                if child.is_file() {
                    if !is_supported_converter_file(&child) {
                        continue;
                    }
                    let dedup_key = fs::canonicalize(&child)
                        .unwrap_or_else(|_| dir_key.join(entry.file_name()));
                    if seen_files.insert(dedup_key) {
                        push_file_entry(&child, out);
                    }
                } else {
                    collect_path_recursive(&child, seen_files, visited_dirs, out);
                }
            }
        }
    }
}

fn push_file_entry(path: &Path, out: &mut Vec<ScannedFileEntry>) {
    let size_bytes = fs::metadata(path).map_or(0, |meta| meta.len());
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string_lossy().into_owned());

    out.push(ScannedFileEntry {
        path: path.to_string_lossy().into_owned(),
        name,
        size_bytes,
        size_formatted: format_size(size_bytes),
        category: classify_category(path),
    });
}

/// Clears the temporary directory contents while preserving the active `webview/` profile.
#[tauri::command]
pub async fn clear_temp_directory_cmd(state: State<'_, AppState>) -> Result<usize, String> {
    let cleanup = state.operations.reserve_cleanup()?;
    let temp_dir = state.paths.temp_directory().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let _cleanup = cleanup;
        clear_temp_directory_sync(&temp_dir)
    })
    .await
    .map_err(|err| format!("Background temporary files cleanup failed: {err}"))?
}

fn clear_temp_directory_sync(temp_dir: &Path) -> Result<usize, String> {
    if !temp_dir.exists() {
        return Ok(0);
    }

    let mut removed = 0usize;
    let entries = fs::read_dir(temp_dir).map_err(|err| err.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_name().and_then(|n| n.to_str()) == Some("webview") {
            continue;
        }
        let ok = if path.is_dir() {
            fs::remove_dir_all(&path).is_ok()
        } else {
            fs::remove_file(&path).is_ok()
        };
        if ok {
            removed += 1;
        }
    }

    info!(removed, "Temporary directory cleanup completed");
    Ok(removed)
}

/// Opens a directory or reveals a file in the system file manager.
#[tauri::command]
pub fn open_path_in_shell_cmd(path: String, reveal_file: bool) -> Result<(), String> {
    let target = PathBuf::from(&path);
    let ok = if reveal_file {
        open_file_location(&target)
    } else {
        open_directory(&target)
    };
    if ok {
        Ok(())
    } else {
        Err("Failed to open path in file manager".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileCategory;
    use tempfile::TempDir;

    #[test]
    fn scan_paths_for_files_recurses_and_deduplicates() {
        let dir = TempDir::new().ok();
        assert!(dir.is_some());
        let Some(dir) = dir else {
            return;
        };

        let nested = dir.path().join("nested");
        assert!(fs::create_dir_all(&nested).is_ok());

        let video = dir.path().join("movie.mkv");
        let doc = nested.join("manual.pdf");
        let os_junk = nested.join(".DS_Store");
        assert!(fs::write(&video, vec![0_u8; 32]).is_ok());
        assert!(fs::write(&doc, vec![1_u8; 16]).is_ok());
        assert!(fs::write(&os_junk, vec![2_u8; 8]).is_ok());

        let scanned = scan_paths_for_files_sync(vec![
            dir.path().to_string_lossy().into_owned(),
            video.to_string_lossy().into_owned(),
        ]);

        assert_eq!(scanned.len(), 2);
        assert!(
            scanned
                .iter()
                .any(|entry| entry.name == "movie.mkv" && entry.category == FileCategory::Video)
        );
        assert!(
            scanned
                .iter()
                .any(|entry| entry.name == "manual.pdf" && entry.category == FileCategory::Document)
        );
    }
}
