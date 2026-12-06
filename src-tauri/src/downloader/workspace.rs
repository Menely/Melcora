//! Operation-owned download staging and binary aliases.
use crate::portable::result::OutputReservation;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) struct DownloadWorkspace {
    pub(super) shim: PathBuf,
    pub(super) staging: PathBuf,
}
impl DownloadWorkspace {
    pub(super) fn create(temp: &Path, destination: &Path) -> std::io::Result<Self> {
        let id = uuid::Uuid::new_v4();
        let workspace = Self {
            shim: temp.join(format!("yt-dlp-shim-{id}")),
            staging: destination.join(format!(".melcora-download-{id}")),
        };
        fs::create_dir_all(destination)?;
        fs::create_dir_all(temp)?;
        fs::create_dir(&workspace.shim)?;
        fs::create_dir(&workspace.staging)?;
        Ok(workspace)
    }
    pub(super) fn publish(
        &self,
        destination: &Path,
        announced: &[PathBuf],
        token: &tokio_util::sync::CancellationToken,
    ) -> crate::Result<()> {
        let root = fs::canonicalize(&self.staging)?;
        for path in announced {
            if !fs::canonicalize(path)?.starts_with(&root) {
                return Err(crate::MelcoraError::InvalidInput(
                    "Download result escaped its staging directory".into(),
                ));
            }
        }
        let mut files = Vec::new();
        let mut pending = vec![self.staging.clone()];
        while let Some(directory) = pending.pop() {
            for entry in fs::read_dir(directory)? {
                if token.is_cancelled() {
                    return Err(crate::MelcoraError::Cancelled);
                }
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_symlink() {
                    return Err(crate::MelcoraError::InvalidInput(
                        "Download result contains a symbolic link".into(),
                    ));
                }
                if kind.is_dir() {
                    pending.push(entry.path());
                    continue;
                }
                if !kind.is_file() || entry.metadata()?.len() == 0 {
                    continue;
                }
                let path = entry.path();
                let relative = path
                    .strip_prefix(&self.staging)
                    .map_err(|error| std::io::Error::other(error.to_string()))?;
                if path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| matches!(ext, "part" | "ytdl" | "temp"))
                {
                    continue;
                }
                files.push((path.clone(), relative.to_path_buf()));
            }
        }
        // Reserve the entire set before publishing anything. One shared suffix keeps media,
        // subtitles and metadata associated even when another download uses the same title.
        for index in 0..10000 {
            let mut reservations = Vec::with_capacity(files.len());
            for (source, relative) in &files {
                let output = grouped_output(destination, relative, announced, index)?;
                if let Some(parent) = output.parent() {
                    fs::create_dir_all(parent)?;
                }
                let reservation = OutputReservation::acquire(output.clone(), false)?;
                if reservation.path() != output {
                    break;
                }
                reservations.push((source, reservation));
            }
            if reservations.len() != files.len() {
                continue;
            }
            for (source, reservation) in &reservations {
                if token.is_cancelled() {
                    return Err(crate::MelcoraError::Cancelled);
                }
                reservation.commit(source)?;
            }
            return Ok(());
        }
        Err(std::io::Error::other("Failed to reserve download output set").into())
    }
}
fn grouped_output(
    destination: &Path,
    relative: &Path,
    announced: &[PathBuf],
    index: usize,
) -> std::io::Result<PathBuf> {
    if index == 0 {
        return Ok(destination.join(relative));
    }
    let name = relative
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| std::io::Error::other("Invalid download output filename"))?;
    let base = announced
        .iter()
        .filter_map(|path| path.file_stem().and_then(|name| name.to_str()))
        .filter(|stem| {
            name.strip_prefix(stem)
                .is_some_and(|rest| rest.starts_with('.'))
        })
        .min_by_key(|stem| stem.len())
        .or_else(|| relative.file_stem().and_then(|name| name.to_str()))
        .ok_or_else(|| std::io::Error::other("Invalid download output stem"))?;
    let renamed = format!("{base}_{index}{}", &name[base.len()..]);
    Ok(destination.join(relative.with_file_name(renamed)))
}

impl Drop for DownloadWorkspace {
    fn drop(&mut self) {
        for path in [&self.shim, &self.staging] {
            if let Err(error) = fs::remove_dir_all(path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(%error, path=%path.display(), "Failed to remove owned download workspace");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parallel_downloads_keep_matching_media_and_subtitles()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let destination = root.path().join("output");
        let temp = root.path().join("temp");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let mut workers = Vec::new();
        for content in [b"first".as_slice(), b"second".as_slice()] {
            let workspace = DownloadWorkspace::create(&temp, &destination)?;
            let video = workspace.staging.join("video.mp4");
            fs::write(&video, content)?;
            fs::write(workspace.staging.join("video.en.vtt"), content)?;
            let barrier = barrier.clone();
            let destination = destination.clone();
            workers.push(std::thread::spawn(move || {
                barrier.wait();
                workspace.publish(
                    &destination,
                    &[video],
                    &tokio_util::sync::CancellationToken::new(),
                )
            }));
        }
        for worker in workers {
            worker.join().map_err(|_| "Publication worker panicked")??;
        }
        for suffix in ["", "_1"] {
            assert_eq!(
                fs::read(destination.join(format!("video{suffix}.mp4")))?,
                fs::read(destination.join(format!("video{suffix}.en.vtt")))?
            );
        }
        assert_eq!(fs::read_dir(&destination)?.count(), 4);
        Ok(())
    }

    #[test]
    fn publication_preserves_existing_files_and_cleans_owned_staging() -> crate::Result<()> {
        let root = tempfile::tempdir()?;
        let destination = root.path().join("output");
        let temp = root.path().join("temp");
        let workspace = DownloadWorkspace::create(&temp, &destination)?;
        let other = DownloadWorkspace::create(&temp, &destination)?;
        assert_ne!(workspace.shim, other.shim);
        assert_ne!(workspace.staging, other.staging);
        fs::write(destination.join("video.mp4"), b"existing")?;
        let video = workspace.staging.join("video.mp4");
        fs::write(&video, b"downloaded")?;
        fs::write(workspace.staging.join("video.en.vtt"), b"subtitle")?;
        fs::write(workspace.staging.join("leftover.mp4.part"), b"unfinished")?;
        workspace.publish(
            &destination,
            &[video],
            &tokio_util::sync::CancellationToken::new(),
        )?;
        assert_eq!(fs::read(destination.join("video.mp4"))?, b"existing");
        assert_eq!(fs::read(destination.join("video_1.mp4"))?, b"downloaded");
        assert_eq!(fs::read(destination.join("video_1.en.vtt"))?, b"subtitle");
        assert!(!destination.join("leftover.mp4.part").exists());
        let staging = workspace.staging.clone();
        let shim = workspace.shim.clone();
        drop(workspace);
        assert!(!staging.exists());
        assert!(!shim.exists());
        assert!(other.staging.exists());
        Ok(())
    }
}
