//! Media container stream extraction: models, filter rules,
//! tri-state checkbox stream tree, and label formatting.

pub mod filter;
pub mod formatter;
pub mod tree;

pub use filter::{ExtractorFilterEngine, FilterRuleMap, collect_track_options};
pub use formatter::{
    build_file_caption, format_file_size, format_track_label, get_track_icon_glyph,
    normalize_language, resolve_file_glyph,
};
pub use tree::{ExtractorTreeNode, build_extraction_jobs};

use crate::encoders::ProgressCallback;
use crate::error::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Stream type inside a media container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamKind {
    /// Video stream.
    Video,
    /// Audio track.
    Audio,
    /// Subtitle track.
    Subtitle,
    /// Attachment (for example, fonts inside an MKV container).
    Attachment,
}

impl StreamKind {
    /// Returns the ffprobe-compatible string identifier for this stream type.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Subtitle => "subtitle",
            Self::Attachment => "attachment",
        }
    }

    /// Parses an ffprobe stream type name into [`StreamKind`] without allocations.
    #[must_use]
    pub fn from_ffprobe_str(value: &str) -> Option<Self> {
        let trimmed = value.trim();
        if trimmed.eq_ignore_ascii_case("video") {
            Some(Self::Video)
        } else if trimmed.eq_ignore_ascii_case("audio") {
            Some(Self::Audio)
        } else if trimmed.eq_ignore_ascii_case("subtitle") {
            Some(Self::Subtitle)
        } else if trimmed.eq_ignore_ascii_case("attachment") {
            Some(Self::Attachment)
        } else {
            None
        }
    }
}

/// Detailed metadata for a single stream inside a media file.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaStreamInfo {
    /// Absolute stream index in the container.
    pub index: i32,
    /// Stream type (`video`, `audio`, `subtitle`, `attachment`).
    #[serde(rename = "Type")]
    pub stream_type: String,
    /// Short codec name.
    pub codec: String,
    /// Full codec name.
    pub codec_long_name: String,
    /// Codec profile.
    pub profile: String,
    /// Frame width (for video).
    pub width: u32,
    /// Frame height (for video).
    pub height: u32,
    /// Number of audio channels (for audio).
    pub channels: u32,
    /// Stream language code.
    pub language: String,
    /// Embedded filename (for attachments).
    pub filename: String,
    /// Track title from metadata.
    pub title: String,
}

/// Flags controlling which stream types are extracted and how they are packaged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractionFlags {
    /// Whether to extract video streams.
    pub extract_video: bool,
    /// Whether to extract audio tracks.
    pub extract_audio: bool,
    /// Whether to extract subtitles.
    pub extract_subtitles: bool,
    /// Whether to extract fonts (attachments).
    pub extract_fonts: bool,
    /// Whether to mux extracted streams into containers.
    pub pack_to_containers: bool,
    /// Whether to create a separate subfolder for each file's outputs.
    pub create_subfolder: bool,
}

impl Default for ExtractionFlags {
    fn default() -> Self {
        Self {
            extract_video: true,
            extract_audio: true,
            extract_subtitles: true,
            extract_fonts: true,
            pack_to_containers: false,
            create_subfolder: true,
        }
    }
}

/// Job for extracting streams from a media container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractionJob {
    /// Unique job identifier.
    pub id: Uuid,
    /// Absolute path to the source file.
    pub input_file_path: PathBuf,
    /// Absolute path to the destination directory.
    pub output_directory: PathBuf,
    /// Stream filtering and packaging flags.
    #[serde(flatten)]
    pub flags: ExtractionFlags,
    /// Absolute indices of user-selected streams.
    /// `None` selects all streams of enabled types; `Some(vec![])` selects nothing.
    pub selected_streams: Option<Vec<i32>>,
    /// Pre-probed stream metadata to skip redundant ffprobe invocations.
    pub known_streams: Option<Vec<MediaStreamInfo>>,
}

impl ExtractionJob {
    /// Creates a new stream extraction job.
    #[must_use]
    pub fn create(
        input_file_path: impl Into<PathBuf>,
        output_directory: impl Into<PathBuf>,
        flags: ExtractionFlags,
        selected_streams: Option<Vec<i32>>,
        known_streams: Option<Vec<MediaStreamInfo>>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            input_file_path: input_file_path.into(),
            output_directory: output_directory.into(),
            flags,
            selected_streams,
            known_streams,
        }
    }
}

/// Intermediate progress report for a stream extraction job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractionProgress {
    /// Job identifier.
    pub job_id: Uuid,
    /// Name of the file being processed.
    pub file_name: String,
    /// Completion percentage (`0.0..=100.0`).
    pub percent_complete: f64,
    /// Number of completed jobs.
    pub completed_jobs: usize,
}

/// Outcome of a stream extraction job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractionResult {
    /// Original job identifier.
    pub job_id: Uuid,
    /// Whether extraction succeeded.
    pub is_success: bool,
    /// Error message (empty string on success).
    pub error_message: String,
    /// Original source file path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_file_path: Option<String>,
    /// Representative output file path for opening/revealing in file manager.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
}

impl ExtractionResult {
    /// Creates a successful extraction result.
    #[must_use]
    pub fn success(job_id: Uuid) -> Self {
        Self {
            job_id,
            is_success: true,
            error_message: String::new(),
            input_file_path: None,
            output_path: None,
        }
    }

    /// Creates a failed extraction result.
    #[must_use]
    pub fn failure(job_id: Uuid, error_message: impl Into<String>) -> Self {
        Self {
            job_id,
            is_success: false,
            error_message: error_message.into(),
            input_file_path: None,
            output_path: None,
        }
    }

    /// Attaches the source input file path to this extraction result.
    #[must_use]
    pub fn with_input_path(mut self, input_path: &Path) -> Self {
        self.input_file_path = Some(input_path.to_string_lossy().into_owned());
        self
    }

    /// Attaches the output file path to this extraction result.
    #[must_use]
    pub fn with_output_path(mut self, output_path: &Path) -> Self {
        self.output_path = Some(output_path.to_string_lossy().into_owned());
        self
    }
}

/// Service contract for batch stream extraction from media containers.
#[async_trait]
pub trait StreamExtractor: Send + Sync {
    /// Executes a batch of stream extraction jobs.
    async fn extract(
        &self,
        jobs: Vec<ExtractionJob>,
        on_progress: Option<ProgressCallback<ExtractionProgress>>,
        cancellation_token: CancellationToken,
    ) -> Result<Vec<ExtractionResult>>;

    /// Inspects stream metadata inside the specified file.
    async fn inspect_streams(
        &self,
        file_path: &Path,
        cancellation_token: CancellationToken,
    ) -> Result<Vec<MediaStreamInfo>>;
}
