//! Binary locator, UI tool registry, system shell, and taskbar progress.

pub mod locator;
pub mod packages;
pub mod registry;
pub mod shell;
pub mod taskbar;

use crate::error::Result;
use std::path::PathBuf;

pub use locator::{PortableToolLocator, exe_file_name};
pub use registry::{
    ToolCategoryInfo, ToolDefinition, all_tools, find_tool_by_tag, home_categories,
    resolve_log_source_from_target,
};
pub use shell::{open_directory, open_file_location};
pub use taskbar::{SystemTaskbarProgress, TaskbarProgress, TaskbarProgressState};

/// Contract for locating binary tools in `tools/` and system paths.
pub trait ToolLocator: Send + Sync {
    /// Returns the path to `ffmpeg`.
    fn ffmpeg_path(&self) -> Result<PathBuf>;

    /// Returns the path to `ffprobe`.
    fn ffprobe_path(&self) -> Result<PathBuf>;

    /// Returns the path to `qaac64`.
    fn qaac_path(&self) -> Result<PathBuf>;

    /// Returns the path to `refalac64`.
    fn refalac_path(&self) -> Result<PathBuf>;

    /// Returns the path to `mkvmerge`.
    fn mkvmerge_path(&self) -> Result<PathBuf>;

    /// Returns the path to `mkvextract` for extracting MKV tracks.
    fn mkvextract_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "mkvextract".to_owned(),
            details: "Tool lookup is not implemented by this locator".to_owned(),
        })
    }

    /// Returns the path to `mkvpropedit` for editing MKV properties.
    fn mkvpropedit_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "mkvpropedit".to_owned(),
            details: "Tool lookup is not implemented by this locator".to_owned(),
        })
    }

    /// Returns the path to `qpdf` for processing PDF pages.
    fn qpdf_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "qpdf".to_owned(),
            details: "Tool lookup is not implemented by this locator".to_owned(),
        })
    }

    /// Returns the path to `exiftool` for editing metadata.
    fn exiftool_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "exiftool".to_owned(),
            details: "Tool lookup is not implemented by this locator".to_owned(),
        })
    }

    /// Returns the path to `magick` (ImageMagick).
    fn image_magick_path(&self) -> Result<PathBuf>;

    /// Returns the path to `soffice` (LibreOffice).
    fn libre_office_path(&self) -> Result<PathBuf>;

    /// Returns the path to `yt-dlp`.
    fn ytdlp_path(&self) -> Result<PathBuf>;

    /// Returns the path to `deno`.
    fn deno_path(&self) -> Result<PathBuf>;

    /// Returns the path to `rembg` CLI for background removal.
    fn rembg_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "rembg".to_owned(),
            details: "Tool lookup is not implemented by this locator".to_owned(),
        })
    }

    /// Silently checks `qaac64` availability without logging an error.
    fn has_qaac(&self) -> bool {
        self.qaac_path().is_ok()
    }
}
