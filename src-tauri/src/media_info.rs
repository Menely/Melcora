//! Models and contract for detailed media file structure analysis (`ffprobe`).

use crate::error::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// Detailed video stream description from a MediaInfo report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaInfoVideoStream {
    /// Stream index in the container.
    pub index: i32,
    /// Short codec name.
    pub codec: String,
    /// Full codec name.
    pub codec_long_name: String,
    /// Frame resolution (e.g., `"1920x1080"`).
    pub resolution: String,
    /// Display aspect ratio.
    pub aspect_ratio: String,
    /// Frame rate (e.g., `"23.98 FPS"`).
    pub fps: String,
    /// Formatted bitrate.
    pub bitrate_formatted: String,
    /// Pixel format.
    pub pixel_format: String,
    /// Color space.
    pub color_space: String,
    /// Dynamic range (`"SDR"`, `"HDR10"`, `"HLG"`).
    pub dynamic_range: String,
}

/// Detailed audio stream description from a MediaInfo report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaInfoAudioStream {
    /// Stream index in the container.
    pub index: i32,
    /// Short codec name.
    pub codec: String,
    /// Full codec name.
    pub codec_long_name: String,
    /// Formatted channel layout (e.g., `"5.1"` or `"Stereo"`).
    pub channels_formatted: String,
    /// Formatted sample rate (e.g., `"48000 Hz"`).
    pub sample_rate_formatted: String,
    /// Formatted bitrate.
    pub bitrate_formatted: String,
    /// Track language.
    pub language: String,
    /// Track title.
    pub title: String,
}

/// Subtitle stream description from a MediaInfo report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaInfoSubtitleStream {
    /// Stream index in the container.
    pub index: i32,
    /// Codec name.
    pub codec: String,
    /// Subtitle language.
    pub language: String,
    /// Track title.
    pub title: String,
}

/// Complete structured media file analysis report.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaInfoDetails {
    /// Full path to the analyzed file.
    pub file_path: String,
    /// File name including extension.
    pub file_name: String,
    /// Formatted file size.
    pub file_size_formatted: String,
    /// Container format name.
    pub format_name: String,
    /// Formatted duration.
    pub duration_formatted: String,
    /// Formatted overall container bitrate.
    pub overall_bitrate_formatted: String,
    /// Video streams list.
    pub video_streams: Vec<MediaInfoVideoStream>,
    /// Audio streams list.
    pub audio_streams: Vec<MediaInfoAudioStream>,
    /// Subtitle tracks list.
    pub subtitle_streams: Vec<MediaInfoSubtitleStream>,
    /// Pretty-printed raw JSON report from ffprobe.
    pub raw_json_report: String,
    /// Formatted text report for reading and copying.
    pub formatted_text_report: String,
}

/// Contract for deep media container analysis via `ffprobe`.
#[async_trait]
pub trait MediaProbe: Send + Sync {
    /// Analyzes a media file and returns a detailed report.
    async fn analyze(
        &self,
        file_path: &Path,
        cancellation_token: CancellationToken,
    ) -> Result<MediaInfoDetails>;
}
