//! Output filename reservation and result publication for concurrent jobs.
use std::{
    fs,
    path::{Path, PathBuf},
};
use tracing::warn;
/// Output filename reservation across concurrent jobs and application instances.
pub struct OutputReservation {
    path: PathBuf,
    marker: PathBuf,
    overwrite: bool,
}
impl OutputReservation {
    /// Reserves a free filename without modifying an existing result.
    pub fn acquire(path: PathBuf, overwrite: bool) -> std::io::Result<Self> {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = path.extension().unwrap_or_default().to_string_lossy();
        for index in 0..10000 {
            let candidate = if index == 0 {
                path.clone()
            } else {
                parent.join(format!("{stem}_{index}.{ext}"))
            };
            if !overwrite && candidate.exists() {
                continue;
            }
            let mut marker_name = candidate.as_os_str().to_os_string();
            marker_name.push(".melcora-reserved");
            let marker = PathBuf::from(marker_name);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&marker)
            {
                Ok(_) => {
                    return Ok(Self {
                        path: candidate,
                        marker,
                        overwrite,
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(std::io::Error::other("Failed to reserve output filename"))
    }
    /// Returns the reserved result path.
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// Commits a verified result while respecting the no-overwrite policy.
    pub fn commit(&self, source: &Path) -> std::io::Result<()> {
        super::commit::commit(source, &self.path, self.overwrite)
    }
}
impl Drop for OutputReservation {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_file(&self.marker) {
            warn!(error=%err,"Failed to release output filename reservation");
        }
    }
}
