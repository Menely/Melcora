//! Helpers for safely constructing output file paths
//! and truncating long diagnostic messages.

use crate::{MelcoraError, Result};
use chrono::Local;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::warn;
use uuid::Uuid;

/// RAII temporary file guard: deletes the temporary file on cancellation or error before result commit.
pub(crate) struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    /// Creates a guard for the specified temporary path.
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    /// Disarms the guard after the temporary file has been successfully moved to its final path.
    pub(crate) fn disarm(&mut self) -> Option<PathBuf> {
        self.path.take()
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(ref path) = self.path
            && path.exists()
            && let Err(err) = fs::remove_file(path)
        {
            warn!(error = %err, path = %path.display(), "Failed to remove temporary file");
        }
    }
}

/// Builds a unique output file path in `output_dir`, appending a numeric suffix
/// when `overwrite_existing == false` to avoid overwriting an existing file.
#[must_use]
pub fn build_output_path(
    output_dir: &Path,
    input_file: &Path,
    extension: &str,
    overwrite_existing: bool,
) -> PathBuf {
    build_output_path_with_suffix(output_dir, input_file, extension, "", overwrite_existing)
}

/// Builds an output file path with an optional custom filename suffix
/// and overwrite protection when `overwrite_existing == false`.
#[must_use]
pub fn build_output_path_with_suffix(
    output_dir: &Path,
    input_file: &Path,
    extension: &str,
    suffix: &str,
    overwrite_existing: bool,
) -> PathBuf {
    let ext = extension.trim_start_matches('.');
    let raw_base = input_file
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("output");
    let clean_suffix = sanitize_filename_suffix(suffix);
    let base_name = format!("{raw_base}{clean_suffix}");

    let candidate = output_dir.join(format!("{base_name}.{ext}"));
    if overwrite_existing || !candidate.exists() {
        return candidate;
    }

    for idx in 1..1000_u32 {
        let unique = output_dir.join(format!("{base_name}_{idx}.{ext}"));
        if !unique.exists() {
            return unique;
        }
    }

    let stamp = Local::now().format("%H%M%S%3f");
    output_dir.join(format!("{base_name}_{stamp}.{ext}"))
}

/// Sanitizes a custom filename suffix by removing characters disallowed in OS paths.
#[must_use]
pub fn sanitize_filename_suffix(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|ch| {
            !ch.is_control() && !matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .collect()
}

/// Checks whether two paths refer to the same file
/// (accounting for Windows and macOS APFS case-insensitivity as well as symlinks).
#[must_use]
pub fn are_same_path(first: &Path, second: &Path) -> bool {
    if let (Ok(canon_a), Ok(canon_b)) = (fs::canonicalize(first), fs::canonicalize(second)) {
        return canon_a == canon_b;
    }

    let abs_a = normalize_with_parent_canonical(first);
    let abs_b = normalize_with_parent_canonical(second);

    #[cfg(any(windows, target_os = "macos"))]
    {
        abs_a
            .to_string_lossy()
            .eq_ignore_ascii_case(&abs_b.to_string_lossy())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        abs_a == abs_b
    }
}

fn normalize_with_parent_canonical(path: &Path) -> PathBuf {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    if let (Some(parent), Some(name)) = (abs.parent(), abs.file_name())
        && let Ok(canon_parent) = fs::canonicalize(parent)
    {
        return canon_parent.join(name);
    }
    abs
}

/// Ensures the output path does not match the input file;
/// if they match, appends a `_converted` suffix.
#[must_use]
pub fn ensure_not_same_as_input(input_file: &Path, output_path: PathBuf) -> PathBuf {
    if !are_same_path(input_file, &output_path) {
        return output_path;
    }

    let parent = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stem = output_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let ext = output_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let converted_input = PathBuf::from(format!("{stem}_converted.{ext}"));
    build_output_path(parent, &converted_input, ext, false)
}

/// Builds a temporary file path next to the final result, preserving the extension
/// so external tools select the right muxer.
#[must_use]
pub fn build_temp_output_path(final_path: &Path) -> PathBuf {
    let parent = final_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stem = final_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let ext = final_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("tmp");
    let id = Uuid::new_v4().simple();

    parent.join(format!("{stem}.tmp-{id}.{ext}"))
}

/// Creates the destination directory if missing and returns a clear error on failure.
pub fn ensure_directory(dir: &Path) -> Result<()> {
    if dir.as_os_str().is_empty() {
        return Ok(());
    }

    fs::create_dir_all(dir).map_err(|err| {
        MelcoraError::InvalidInput(format!(
            "Failed to prepare destination folder '{}': {err}",
            dir.display()
        ))
    })
}

/// Converts a path to an absolute form so filenames starting with `-` are not treated as CLI options.
#[must_use]
pub fn ensure_rooted(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

/// Truncates text to a character limit, appending a truncation notice.
#[must_use]
pub fn truncate_text(text: &str, max_chars: usize) -> String {
    if text.is_empty() {
        return String::new();
    }

    match text.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => format!("{}… (output truncated)", &text[..byte_idx]),
        None => text.to_owned(),
    }
}

/// Checks that the result path exists and is a non-empty regular file.
pub fn is_nonempty_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

pub use super::result::OutputReservation;

#[cfg(test)]
mod regression_tests {
    use super::*;
    #[test]
    fn commit_rejects_empty_result() -> std::io::Result<()> {
        let dir = tempfile::TempDir::new()?;
        let source = dir.path().join("empty.tmp");
        fs::write(&source, [])?;
        let reserved = OutputReservation::acquire(dir.path().join("out.bin"), true)?;
        assert!(reserved.commit(&source).is_err());
        Ok(())
    }
}
