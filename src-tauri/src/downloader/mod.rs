//! Media downloader powered by `yt-dlp`: format models, grouping,
//! language normalization, manifest parsing, and launch flag preparation.

pub mod flags;
pub mod grouping;
pub mod manifest;
pub mod netrc;
pub mod parser;
mod workspace;
pub mod ytdlp;

pub use flags::{
    DownloadFlagsOptions, audio_format_arg, build_download_flags, build_extra_flags,
    estimate_total_size_mb, format_download_progress, resolve_browser_name,
};
pub use grouping::{
    GroupedMediaFormats, audio_track_group_key, audio_track_name, group_formats,
    normalize_language_code, parse_quality_for_sort, video_quality_label,
};
pub use netrc::write_netrc;
pub use ytdlp::YtdlpDownloader;

use crate::encoders::ProgressCallback;
use crate::error::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[inline]
fn starts_with_ignore_ascii_case(value: &str, prefix: &[u8]) -> bool {
    value
        .as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Description of an individual media format available for download via `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VideoFormat {
    /// `yt-dlp` format identifier.
    pub format_id: String,
    /// Container extension (`mp4`, `webm`, `m4a`, etc.).
    pub extension: String,
    /// Video resolution (or `"Audio"` for audio tracks).
    pub resolution: String,
    /// Formatted file size.
    pub file_size: String,
    /// Video codec (or `"none"`).
    pub video_codec: String,
    /// Audio codec (or `"none"`).
    pub audio_codec: String,
    /// Frame rate.
    pub fps: String,
    /// `yt-dlp` format note or manifest label.
    pub note: String,
    /// Audio track status (`"Built-in audio"` / `"Will merge audio"`).
    pub audio_status: String,
    /// Dynamic range (`"SDR"`, `"HDR"`).
    pub hdr: String,
    /// Formatted bitrate.
    pub bitrate: String,
    /// Track language code.
    pub language: String,
}

/// Group of formats sharing a quality level, or a category separator for the downloader UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VideoFormatGroup {
    /// Quality label or separator title.
    pub quality: String,
    /// Whether this entry is a visual separator rather than a format row.
    pub is_separator: bool,
    /// Available container/codec variants in this group.
    pub formats: Vec<VideoFormat>,
    /// Index of the selected format inside `formats`.
    pub selected_index: Option<usize>,
    /// Whether this group is checked by the user for download.
    pub is_selected: bool,
}

impl VideoFormatGroup {
    /// Groups formats, sorting Russian audio tracks first when `prefer_m4a` is set,
    /// and selects the default format (`m4a` for audio, `mp4` for video).
    #[must_use]
    pub fn new(quality: impl Into<String>, formats: Vec<VideoFormat>, prefer_m4a: bool) -> Self {
        let mut sorted = formats;
        if prefer_m4a {
            sorted.sort_by_key(|f| Reverse(starts_with_ignore_ascii_case(&f.language, b"ru")));
        }

        let selected_index = if prefer_m4a {
            sorted
                .iter()
                .position(|f| starts_with_ignore_ascii_case(&f.language, b"ru"))
                .or_else(|| {
                    sorted
                        .iter()
                        .position(|f| f.extension.eq_ignore_ascii_case("m4a"))
                })
                .or_else(|| (!sorted.is_empty()).then_some(0))
        } else {
            sorted
                .iter()
                .position(|f| f.extension.eq_ignore_ascii_case("mp4"))
                .or_else(|| (!sorted.is_empty()).then_some(0))
        };

        Self {
            quality: quality.into(),
            is_separator: false,
            formats: sorted,
            selected_index,
            is_selected: false,
        }
    }

    /// Creates a visual category separator in the format list.
    #[must_use]
    pub fn separator(title: impl Into<String>) -> Self {
        Self {
            quality: title.into(),
            is_separator: true,
            formats: Vec::new(),
            selected_index: None,
            is_selected: false,
        }
    }

    /// Returns the currently selected format in this group.
    #[must_use]
    pub fn selected_format(&self) -> Option<&VideoFormat> {
        self.selected_index.and_then(|idx| self.formats.get(idx))
    }
}

/// Description of a subtitle track available for download via `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SubtitleFormat {
    /// Language code (`ru`, `en`, etc.).
    pub language_code: String,
    /// Display name of the language/track.
    pub name: String,
    /// Subtitle file extension (`srt`, `vtt`, `ass`).
    pub ext: String,
    /// Whether the subtitles are auto-generated.
    pub is_auto_generated: bool,
}

/// Group of subtitle formats for a single language with preferred extension selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SubtitleFormatGroup {
    /// Group language code.
    pub language_code: String,
    /// Sorted subtitle variants (`srt` first, then `vtt`).
    pub formats: Vec<SubtitleFormat>,
    /// Index of the selected format.
    pub selected_index: Option<usize>,
    /// Whether this track is selected for download.
    pub is_selected: bool,
}

impl SubtitleFormatGroup {
    /// Creates a subtitle group, preferring `srt` first, then `vtt`.
    #[must_use]
    pub fn new(language_code: impl Into<String>, formats: Vec<SubtitleFormat>) -> Self {
        let mut sorted = formats;
        sorted.sort_by_key(|f| {
            let is_srt = f.ext.eq_ignore_ascii_case("srt");
            let is_vtt = f.ext.eq_ignore_ascii_case("vtt");
            (Reverse(is_srt || is_vtt), Reverse(is_srt))
        });

        let selected_index = sorted
            .iter()
            .position(|f| f.ext.eq_ignore_ascii_case("srt"))
            .or_else(|| {
                sorted
                    .iter()
                    .position(|f| f.ext.eq_ignore_ascii_case("vtt"))
            })
            .or_else(|| (!sorted.is_empty()).then_some(0));

        Self {
            language_code: language_code.into(),
            formats: sorted,
            selected_index,
            is_selected: false,
        }
    }

    /// Returns the currently selected subtitle format.
    #[must_use]
    pub fn selected_format(&self) -> Option<&SubtitleFormat> {
        self.selected_index.and_then(|idx| self.formats.get(idx))
    }
}

/// Aggregated video metadata obtained from `yt-dlp` and enriched from manifests.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VideoMetadata {
    /// Video identifier.
    pub id: String,
    /// Video title.
    pub title: String,
    /// Channel name or source domain.
    pub channel: String,
    /// View count (string representation).
    pub view_count: String,
    /// Formatted duration.
    pub duration: String,
    /// Video thumbnail URL.
    pub thumbnail_url: String,
    /// Available video and audio formats.
    pub formats: Vec<VideoFormat>,
    /// Available subtitle tracks.
    pub subtitles: Vec<SubtitleFormat>,
}

/// Media download progress reported by `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DownloadProgress {
    /// Download percentage (`0.0..=100.0`).
    pub percent: f64,
    /// Download speed (e.g., `"4.5MiB/s"`).
    pub speed: String,
    /// Estimated time remaining (e.g., `"00:12"` or `"--"`).
    pub eta: String,
    /// Total file size as a string.
    pub total_size: String,
    /// Raw status line from `yt-dlp`.
    pub status_line: String,
}

impl Default for DownloadProgress {
    fn default() -> Self {
        Self {
            percent: 0.0,
            speed: String::new(),
            eta: "--".to_owned(),
            total_size: String::new(),
            status_line: String::new(),
        }
    }
}

/// Parameters for downloading media via [`MediaDownloader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    /// URL of the video page or streaming manifest.
    pub url: String,
    /// Directory where downloaded files will be saved.
    pub output_directory: PathBuf,
    /// `yt-dlp` format selector (`-f`), e.g., `"bestvideo+bestaudio/best"`.
    pub format_selector: String,
    /// Target audio conversion format (`-x --audio-format`), if required.
    pub audio_convert_format: Option<String>,
    /// Additional `yt-dlp` flags (e.g., cookies or netrc).
    pub extra_flags: Option<String>,
}

/// Contract for downloading media content and fetching video metadata.
#[async_trait]
pub trait MediaDownloader: Send + Sync {
    /// Downloads media content according to [`DownloadRequest`].
    async fn download(
        &self,
        request: DownloadRequest,
        on_progress: ProgressCallback<DownloadProgress>,
        cancellation_token: CancellationToken,
    ) -> Result<()>;

    /// Fetches metadata about the video and its available formats.
    async fn fetch_info(
        &self,
        url: &str,
        extra_flags: Option<&str>,
        cancellation_token: CancellationToken,
    ) -> Result<VideoMetadata>;
}
