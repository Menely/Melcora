//! Validated settings and FFmpeg arguments for video transcoding.
use crate::{MelcoraError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Explicit video encoding choices shared with the frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscodeOptions {
    /// Output container: mkv, mp4 or webm.
    pub container: String,
    /// Software codec: h264, hevc, av1 or vp9.
    pub codec: String,
    /// Encoder-specific constant quality value.
    pub quality: u8,
    /// Encoder-specific speed preset.
    pub preset: String,
    /// Audio processing: copy, aac, opus or remove.
    pub audio_mode: String,
    /// Audio bitrate used when encoding, in kilobits per second.
    pub audio_bitrate_kbps: u16,
    /// Subtitle processing: copy, text or remove.
    pub subtitle_mode: String,
    /// Shared output directory, unless saving beside each source.
    pub output_directory: PathBuf,
    /// Save each output next to its source.
    pub save_alongside_original: bool,
    /// Filename suffix added before the extension.
    pub suffix: String,
    /// Allow replacing an existing output, never the input itself.
    pub overwrite: bool,
    /// Number of simultaneously encoded files (1 through 4).
    pub max_concurrent: usize,
}
impl Default for TranscodeOptions {
    fn default() -> Self {
        Self {
            container: "mkv".into(),
            codec: "h264".into(),
            quality: 23,
            preset: "medium".into(),
            audio_mode: "copy".into(),
            audio_bitrate_kbps: 192,
            subtitle_mode: "copy".into(),
            output_directory: PathBuf::new(),
            save_alongside_original: true,
            suffix: "_transcoded".into(),
            overwrite: false,
            max_concurrent: 1,
        }
    }
}
impl TranscodeOptions {
    /// Rejects unsupported combinations before starting any process.
    pub fn validate(&self) -> Result<()> {
        let invalid = |message: &str| MelcoraError::InvalidInput(message.into());
        if !["mkv", "mp4", "webm"].contains(&self.container.as_str()) {
            return Err(invalid("Unsupported transcoder container"));
        }
        if !["h264", "hevc", "av1", "vp9"].contains(&self.codec.as_str()) {
            return Err(invalid("Unsupported transcoder codec"));
        }
        if (self.container == "webm" && !["av1", "vp9"].contains(&self.codec.as_str()))
            || (self.container == "mp4" && self.codec == "vp9")
        {
            return Err(invalid(
                "The selected video codec is not supported by this container",
            ));
        }
        let presets = [
            "ultrafast",
            "superfast",
            "veryfast",
            "faster",
            "fast",
            "medium",
            "slow",
            "slower",
            "veryslow",
        ];
        let preset_valid = match self.codec.as_str() {
            "h264" | "hevc" => presets.contains(&self.preset.as_str()),
            "av1" => (0..=13).any(|p| p.to_string() == self.preset),
            _ => (0..=5).any(|p| p.to_string() == self.preset),
        };
        if !preset_valid
            || self.quality
                > if ["h264", "hevc"].contains(&self.codec.as_str()) {
                    51
                } else {
                    63
                }
        {
            return Err(invalid(
                "Quality or speed preset is outside the selected encoder range",
            ));
        }
        if !["copy", "aac", "opus", "remove"].contains(&self.audio_mode.as_str())
            || !(32..=512).contains(&self.audio_bitrate_kbps)
        {
            return Err(invalid(
                "Invalid audio mode or bitrate (expected 32..512 kbps)",
            ));
        }
        if self.container == "webm" && !["opus", "remove"].contains(&self.audio_mode.as_str())
            || self.container == "mp4" && !["aac", "remove"].contains(&self.audio_mode.as_str())
        {
            return Err(invalid(
                "Choose AAC for MP4 or Opus for WebM; audio copy is available in MKV",
            ));
        }
        if !["copy", "text", "remove"].contains(&self.subtitle_mode.as_str())
            || self.subtitle_mode == "copy" && self.container != "mkv"
        {
            return Err(invalid(
                "Subtitle copying is supported in MKV; select text conversion or removal",
            ));
        }
        if !(1..=4).contains(&self.max_concurrent) {
            return Err(invalid(
                "Concurrent transcoding jobs must be between 1 and 4",
            ));
        }
        if !self.save_alongside_original && self.output_directory.as_os_str().is_empty() {
            return Err(invalid("Select an output directory"));
        }
        if self.suffix.len() > 128
            || self
                .suffix
                .chars()
                .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
        {
            return Err(invalid(
                "Output suffix contains unsupported characters or is too long",
            ));
        }
        Ok(())
    }
}

/// Builds arguments after options validation; source pixel depth is negotiated by FFmpeg.
#[must_use]
pub fn build_arguments(options: &TranscodeOptions, input: &Path, output: &Path) -> Vec<String> {
    use crate::portable::output_path::ensure_rooted;
    let codec = match options.codec.as_str() {
        "hevc" => "libx265",
        "av1" => "libsvtav1",
        "vp9" => "libvpx-vp9",
        _ => "libx264",
    };
    let mut args: Vec<String> = [
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-stats",
        "-y",
        "-i",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    args.extend([
        ensure_rooted(input),
        "-map".into(),
        "0:v:0".into(),
        "-c:v".into(),
        codec.into(),
        "-crf".into(),
        options.quality.to_string(),
    ]);
    if options.codec == "vp9" {
        args.extend([
            "-b:v".into(),
            "0".into(),
            "-cpu-used".into(),
            options.preset.clone(),
        ]);
    } else {
        args.extend(["-preset".into(), options.preset.clone()]);
    }
    if options.audio_mode == "remove" {
        args.push("-an".into());
    } else {
        args.extend([
            "-map".into(),
            "0:a?".into(),
            "-c:a".into(),
            match options.audio_mode.as_str() {
                "aac" => "aac",
                "opus" => "libopus",
                _ => "copy",
            }
            .into(),
        ]);
        if options.audio_mode != "copy" {
            args.extend(["-b:a".into(), format!("{}k", options.audio_bitrate_kbps)]);
        }
    }
    if options.subtitle_mode == "remove" {
        args.push("-sn".into());
    } else {
        let subtitle_codec = if options.subtitle_mode == "copy" {
            "copy"
        } else {
            match options.container.as_str() {
                "mp4" => "mov_text",
                "webm" => "webvtt",
                _ => "srt",
            }
        };
        args.extend([
            "-map".into(),
            "0:s?".into(),
            "-c:s".into(),
            subtitle_codec.into(),
        ]);
        if options.container == "mkv" {
            args.extend(["-map".into(), "0:t?".into(), "-c:t".into(), "copy".into()]);
        }
    }
    args.extend([
        "-map_metadata".into(),
        "0".into(),
        "-map_chapters".into(),
        "0".into(),
    ]);
    if options.container == "mp4" {
        args.extend(["-movflags".into(), "+faststart".into()]);
        if options.codec == "hevc" {
            args.extend(["-tag:v".into(), "hvc1".into()]);
        }
    }
    args.push(ensure_rooted(output));
    args
}
