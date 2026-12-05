//! Локатор бинарников, реестр инструментов интерфейса, системный шелл и панель задач.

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

/// Контракт поиска бинарных инструментов в `tools/` и системных путях.
pub trait ToolLocator: Send + Sync {
    /// Возвращает путь к `ffmpeg`.
    fn ffmpeg_path(&self) -> Result<PathBuf>;

    /// Возвращает путь к `ffprobe`.
    fn ffprobe_path(&self) -> Result<PathBuf>;

    /// Возвращает путь к `qaac64`.
    fn qaac_path(&self) -> Result<PathBuf>;

    /// Возвращает путь к `refalac64`.
    fn refalac_path(&self) -> Result<PathBuf>;

    /// Возвращает путь к `mkvmerge`.
    fn mkvmerge_path(&self) -> Result<PathBuf>;

    /// Возвращает путь к `mkvextract` для извлечения дорожек MKV.
    fn mkvextract_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "mkvextract".to_owned(),
            details: "Поиск инструмента не реализован этим локатором".to_owned(),
        })
    }

    /// Возвращает путь к `mkvpropedit` для редактирования свойств MKV.
    fn mkvpropedit_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "mkvpropedit".to_owned(),
            details: "Поиск инструмента не реализован этим локатором".to_owned(),
        })
    }

    /// Возвращает путь к `qpdf` для обработки страниц PDF.
    fn qpdf_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "qpdf".to_owned(),
            details: "Поиск инструмента не реализован этим локатором".to_owned(),
        })
    }

    /// Возвращает путь к `exiftool` для редактирования метаданных.
    fn exiftool_path(&self) -> Result<PathBuf> {
        Err(crate::MelcoraError::BinaryNotFound {
            tool: "exiftool".to_owned(),
            details: "Поиск инструмента не реализован этим локатором".to_owned(),
        })
    }

    /// Возвращает путь к `magick` (ImageMagick).
    fn image_magick_path(&self) -> Result<PathBuf>;

    /// Возвращает путь к `soffice` (LibreOffice).
    fn libre_office_path(&self) -> Result<PathBuf>;

    /// Возвращает путь к `yt-dlp`.
    fn ytdlp_path(&self) -> Result<PathBuf>;

    /// Возвращает путь к `deno`.
    fn deno_path(&self) -> Result<PathBuf>;

    /// Тихо проверяет доступность `qaac64` без записи ошибки в журнал.
    fn has_qaac(&self) -> bool {
        self.qaac_path().is_ok()
    }
}
