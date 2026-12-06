//! Validated settings and FFmpeg arguments for cross-platform video transcoding.
use super::crop::CropRect;
use crate::{MelcoraError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const CPU_PRESETS: &[&str] = &[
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
const NVENC_PRESETS: &[&str] = &["p1", "p2", "p3", "p4", "p5", "p6", "p7"];
const QSV_PRESETS: &[&str] = &[
    "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow",
];
const QUALITY_TIERS: &[&str] = &["speed", "balanced", "quality"];

/// Explicit video encoding choices shared with the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TranscodeOptions {
    /// Output container: original, mkv, mp4 or webm.
    pub container: String,
    /// Acceleration backend: cpu, nvenc, amf, qsv, vaapi or videotoolbox.
    pub accelerator: String,
    /// Optional Linux VAAPI render node; empty means automatic discovery before execution.
    pub vaapi_device: Option<PathBuf>,
    /// Video codec: h264, hevc, av1 or vp9.
    pub codec: String,
    /// Rate control mode: crf or bitrate.
    pub rate_control: String,
    /// Encoder-specific constant quality value.
    pub quality: u8,
    /// Target video bitrate in kilobits per second (used when `rate_control == "bitrate"`).
    pub video_bitrate_kbps: u32,
    /// Encoder-specific speed preset.
    pub preset: String,
    /// Pixel format / bit depth: auto, yuv420p or yuv420p10le.
    pub pixel_format: String,
    /// Target resolution cap: original, 2160p, 1440p, 1080p, 720p or 480p.
    pub resolution: String,
    /// Target frame rate: original, 60, 30 or 24.
    pub fps: String,
    /// Frame rate mode: vfr (variable/passthrough) or cfr (constant frame rate).
    pub fps_mode: String,
    /// Optional encoder profile: auto, baseline, main, high or main10.
    pub encoder_profile: String,
    /// Optional encoder tuning: none, film, animation, grain or fastdecode.
    pub tune: String,
    /// Deinterlace filter: off, yadif or bwdif.
    pub deinterlace: String,
    /// Spatial/temporal denoise strength: off, light, medium or strong.
    pub denoise: String,
    /// Deblock filter strength: off, weak or strong.
    pub deblock: String,
    /// Sharpen filter strength: off, light or medium.
    pub sharpen: String,
    /// Strip chroma saturation while preserving encoder-compatible pixel formats.
    pub grayscale: bool,
    /// Automatically detect and crop letterbox/pillarbox black bars using reference thresholds.
    pub crop_black_bars: bool,
    /// Audio processing: copy, aac, opus or remove.
    pub audio_mode: String,
    /// Audio bitrate used when encoding, in kilobits per second.
    pub audio_bitrate_kbps: u16,
    /// Audio channel layout when re-encoding: original, stereo or mono.
    pub audio_channels: String,
    /// Loudness normalization profile via EBU R128 (`loudnorm`): off, ebu (-23), balanced (-16) or web (-14).
    pub audio_normalize_mode: String,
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
    /// Copy source metadata tags and chapter markers into the output file.
    pub preserve_metadata: bool,
    /// Number of simultaneously encoded files (1 through 4).
    pub max_concurrent: usize,
}

impl Default for TranscodeOptions {
    fn default() -> Self {
        Self {
            container: "mkv".into(),
            accelerator: "cpu".into(),
            vaapi_device: None,
            codec: "h264".into(),
            rate_control: "crf".into(),
            quality: 23,
            video_bitrate_kbps: 4000,
            preset: "medium".into(),
            pixel_format: "auto".into(),
            resolution: "original".into(),
            fps: "original".into(),
            fps_mode: "vfr".into(),
            encoder_profile: "auto".into(),
            tune: "none".into(),
            deinterlace: "off".into(),
            denoise: "off".into(),
            deblock: "off".into(),
            sharpen: "off".into(),
            grayscale: false,
            crop_black_bars: false,
            audio_mode: "copy".into(),
            audio_bitrate_kbps: 192,
            audio_channels: "original".into(),
            audio_normalize_mode: "off".into(),
            subtitle_mode: "copy".into(),
            output_directory: PathBuf::new(),
            save_alongside_original: true,
            suffix: "_transcoded".into(),
            overwrite: false,
            preserve_metadata: true,
            max_concurrent: 1,
        }
    }
}

impl TranscodeOptions {
    /// Rejects unsupported combinations before starting any process.
    pub fn validate(&self) -> Result<()> {
        self.validate_video()?;
        self.validate_filters()?;
        self.validate_streams()?;
        self.validate_output()?;
        Ok(())
    }

    fn validate_video(&self) -> Result<()> {
        let invalid = |message: &str| MelcoraError::InvalidInput(message.into());
        if !["original", "mkv", "mp4", "webm"].contains(&self.container.as_str()) {
            return Err(invalid("Unsupported transcoder container"));
        }
        if !["cpu", "nvenc", "amf", "qsv", "vaapi", "videotoolbox"]
            .contains(&self.accelerator.as_str())
        {
            return Err(invalid("Unsupported hardware accelerator backend"));
        }
        if !["h264", "hevc", "av1", "vp9"].contains(&self.codec.as_str()) {
            return Err(invalid("Unsupported transcoder codec"));
        }
        if !is_codec_supported_by_accelerator(&self.accelerator, &self.codec) {
            return Err(invalid(
                "The selected video codec is not supported by this hardware accelerator",
            ));
        }
        if (self.container == "webm" && !["av1", "vp9"].contains(&self.codec.as_str()))
            || (self.container == "mp4" && self.codec == "vp9")
        {
            return Err(invalid(
                "The selected video codec is not supported by this container",
            ));
        }
        if !["crf", "bitrate", "lossless"].contains(&self.rate_control.as_str()) {
            return Err(invalid("Unsupported rate control mode"));
        }
        if self.rate_control == "lossless" && !supports_lossless(&self.accelerator, &self.codec) {
            return Err(invalid(
                "Lossless mode is not supported by the selected encoder",
            ));
        }
        if self.rate_control == "bitrate" && !(200..=100_000).contains(&self.video_bitrate_kbps) {
            return Err(invalid("Video bitrate must be between 200 and 100000 kbps"));
        }
        if !is_preset_valid(&self.accelerator, &self.codec, &self.preset)
            || self.quality > max_quality_for(&self.accelerator, &self.codec)
        {
            return Err(invalid(
                "Quality or speed preset is outside the selected encoder range",
            ));
        }
        if !["auto", "yuv420p", "yuv420p10le"].contains(&self.pixel_format.as_str()) {
            return Err(invalid("Unsupported pixel format"));
        }
        if self.pixel_format == "yuv420p10le" && self.accelerator != "cpu" && self.codec == "h264" {
            return Err(invalid(
                "10-bit color depth is not supported by hardware H.264 encoders",
            ));
        }
        if !["original", "2160p", "1440p", "1080p", "720p", "480p"]
            .contains(&self.resolution.as_str())
        {
            return Err(invalid("Unsupported resolution target"));
        }
        if !["original", "60", "30", "24"].contains(&self.fps.as_str()) {
            return Err(invalid("Unsupported frame rate target"));
        }
        if !["vfr", "cfr"].contains(&self.fps_mode.as_str()) {
            return Err(invalid("Unsupported frame rate mode"));
        }
        validate_encoder_profile(&self.codec, &self.pixel_format, &self.encoder_profile)?;
        let valid_tune = if self.accelerator == "cpu" {
            match self.codec.as_str() {
                "h264" => ["none", "film", "animation", "grain", "fastdecode"]
                    .contains(&self.tune.as_str()),
                "hevc" => {
                    ["none", "animation", "grain", "fastdecode"].contains(&self.tune.as_str())
                }
                _ => self.tune == "none",
            }
        } else {
            self.tune == "none"
        };
        if !valid_tune {
            return Err(invalid("Unsupported tuning option for selected encoder"));
        }
        Ok(())
    }

    fn validate_filters(&self) -> Result<()> {
        let invalid = |message: &str| MelcoraError::InvalidInput(message.into());
        if !["off", "yadif", "bwdif"].contains(&self.deinterlace.as_str()) {
            return Err(invalid("Unsupported deinterlace filter mode"));
        }
        if !["off", "light", "medium", "strong"].contains(&self.denoise.as_str()) {
            return Err(invalid("Unsupported denoise filter preset"));
        }
        if !["off", "weak", "strong"].contains(&self.deblock.as_str()) {
            return Err(invalid("Unsupported deblock filter preset"));
        }
        if !["off", "light", "medium"].contains(&self.sharpen.as_str()) {
            return Err(invalid("Unsupported sharpen filter preset"));
        }
        Ok(())
    }

    fn validate_streams(&self) -> Result<()> {
        let invalid = |message: &str| MelcoraError::InvalidInput(message.into());
        if !["copy", "aac", "opus", "remove"].contains(&self.audio_mode.as_str())
            || !(32..=512).contains(&self.audio_bitrate_kbps)
        {
            return Err(invalid(
                "Invalid audio mode or bitrate (expected 32..512 kbps)",
            ));
        }
        if !["original", "stereo", "mono"].contains(&self.audio_channels.as_str()) {
            return Err(invalid("Unsupported audio channel layout"));
        }
        if !["off", "ebu", "balanced", "web"].contains(&self.audio_normalize_mode.as_str()) {
            return Err(invalid("Unsupported audio loudness normalization profile"));
        }
        if (self.container == "webm" && !["opus", "remove"].contains(&self.audio_mode.as_str()))
            || (self.container == "mp4" && !["aac", "remove"].contains(&self.audio_mode.as_str()))
        {
            return Err(invalid(
                "Choose AAC for MP4 or Opus for WebM; audio copy is available in MKV",
            ));
        }
        if !["copy", "text", "remove"].contains(&self.subtitle_mode.as_str())
            || (self.subtitle_mode == "copy"
                && self.container != "mkv"
                && self.container != "original")
        {
            return Err(invalid(
                "Subtitle copying is supported in MKV; select text conversion or removal",
            ));
        }
        Ok(())
    }

    fn validate_output(&self) -> Result<()> {
        let invalid = |message: &str| MelcoraError::InvalidInput(message.into());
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

/// Resolves the effective output container extension for an input file.
#[must_use]
pub fn resolve_output_container(configured: &str, input: &Path) -> String {
    if configured != "original" {
        return configured.to_owned();
    }
    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("mkv" | "mp4" | "webm" | "mov" | "avi" | "m4v" | "ts" | "mts" | "m2ts" | "flv") => {
            ext.unwrap_or_else(|| "mkv".into())
        }
        _ => "mkv".into(),
    }
}

fn validate_encoder_profile(codec: &str, pixel_format: &str, profile: &str) -> Result<()> {
    let invalid = |message: &str| MelcoraError::InvalidInput(message.into());
    if profile == "auto" {
        return Ok(());
    }
    let allowed = match codec {
        "h264" => matches!(profile, "baseline" | "main" | "high"),
        "hevc" => matches!(profile, "main" | "main10"),
        _ => false,
    };
    if !allowed {
        return Err(invalid("Unsupported encoder profile for selected codec"));
    }
    if codec == "h264" && pixel_format == "yuv420p10le" {
        return Err(invalid(
            "Baseline, Main and High profiles are only supported for 8-bit H.264",
        ));
    }
    if profile == "main10" && pixel_format == "yuv420p" {
        return Err(invalid(
            "Main10 encoder profile requires Auto or 10-bit pixel format",
        ));
    }
    Ok(())
}

fn supports_lossless(accelerator: &str, codec: &str) -> bool {
    match accelerator {
        "nvenc" => matches!(codec, "h264" | "hevc" | "av1"),
        "cpu" => matches!(codec, "h264" | "hevc" | "vp9"),
        _ => false,
    }
}

fn is_codec_supported_by_accelerator(accelerator: &str, codec: &str) -> bool {
    match accelerator {
        "nvenc" | "amf" | "qsv" => matches!(codec, "h264" | "hevc" | "av1"),
        "videotoolbox" => matches!(codec, "h264" | "hevc"),
        _ => true,
    }
}

fn is_preset_valid(accelerator: &str, codec: &str, preset: &str) -> bool {
    match accelerator {
        "nvenc" => NVENC_PRESETS.contains(&preset),
        "amf" | "vaapi" | "videotoolbox" => QUALITY_TIERS.contains(&preset),
        "qsv" => QSV_PRESETS.contains(&preset),
        _ => match codec {
            "h264" | "hevc" => CPU_PRESETS.contains(&preset),
            "av1" => (0..=13).any(|p| p.to_string() == preset),
            _ => (0..=5).any(|p| p.to_string() == preset),
        },
    }
}

fn max_quality_for(accelerator: &str, codec: &str) -> u8 {
    if accelerator == "cpu" && matches!(codec, "av1" | "vp9") {
        63
    } else {
        51
    }
}

fn resolve_ffmpeg_video_codec(accelerator: &str, codec: &str) -> &'static str {
    match (accelerator, codec) {
        ("nvenc", "hevc") => "hevc_nvenc",
        ("nvenc", "av1") => "av1_nvenc",
        ("nvenc", _) => "h264_nvenc",
        ("amf", "hevc") => "hevc_amf",
        ("amf", "av1") => "av1_amf",
        ("amf", _) => "h264_amf",
        ("qsv", "hevc") => "hevc_qsv",
        ("qsv", "av1") => "av1_qsv",
        ("qsv", _) => "h264_qsv",
        ("vaapi", "hevc") => "hevc_vaapi",
        ("vaapi", "av1") => "av1_vaapi",
        ("vaapi", "vp9") => "vp9_vaapi",
        ("vaapi", _) => "h264_vaapi",
        ("videotoolbox", "hevc") => "hevc_videotoolbox",
        ("videotoolbox", _) => "h264_videotoolbox",
        (_, "hevc") => "libx265",
        (_, "av1") => "libsvtav1",
        (_, "vp9") => "libvpx-vp9",
        _ => "libx264",
    }
}

/// Builds FFmpeg CLI arguments after options validation.
#[must_use]
pub fn build_arguments(options: &TranscodeOptions, input: &Path, output: &Path) -> Vec<String> {
    build_arguments_with_crop(options, input, output, None)
}

/// Builds FFmpeg CLI arguments with an optional detected crop rectangle applied before scaling.
#[must_use]
pub fn build_arguments_with_crop(
    options: &TranscodeOptions,
    input: &Path,
    output: &Path,
    crop: Option<CropRect>,
) -> Vec<String> {
    use crate::portable::output_path::ensure_rooted;
    let effective_container = resolve_output_container(&options.container, input);
    let mut args: Vec<String> = [
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-stats",
        "-y",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();

    if options.accelerator == "vaapi"
        && let Some(device) = &options.vaapi_device
    {
        args.extend(["-vaapi_device".into(), ensure_rooted(device)]);
    }

    args.extend(["-i".into(), ensure_rooted(input)]);
    append_video_args(options, crop, &mut args);
    append_audio_args(options, &effective_container, &mut args);
    append_subtitle_args(options, &effective_container, &mut args);
    append_metadata_and_mux_args(options, &effective_container, &mut args);
    args.push(ensure_rooted(output));
    args
}

fn append_video_args(options: &TranscodeOptions, crop: Option<CropRect>, args: &mut Vec<String>) {
    let encoder = resolve_ffmpeg_video_codec(&options.accelerator, &options.codec);
    args.extend(["-map".into(), "0:v:0".into(), "-c:v".into(), encoder.into()]);

    match options.accelerator.as_str() {
        "nvenc" => {
            args.extend(["-preset".into(), options.preset.clone()]);
            if options.rate_control == "lossless" {
                args.extend([
                    "-tune".into(),
                    "lossless".into(),
                    "-rc".into(),
                    "constqp".into(),
                    "-qp".into(),
                    "0".into(),
                ]);
            } else if options.rate_control == "bitrate" {
                args.extend([
                    "-rc".into(),
                    "vbr".into(),
                    "-b:v".into(),
                    format!("{}k", options.video_bitrate_kbps),
                ]);
            } else {
                args.extend([
                    "-rc".into(),
                    "vbr".into(),
                    "-cq".into(),
                    options.quality.to_string(),
                    "-b:v".into(),
                    "0".into(),
                ]);
            }
        }
        "amf" => {
            args.extend(["-quality".into(), options.preset.clone()]);
            if options.rate_control == "bitrate" {
                args.extend([
                    "-rc".into(),
                    "vbr_peak".into(),
                    "-b:v".into(),
                    format!("{}k", options.video_bitrate_kbps),
                ]);
            } else {
                let qp = options.quality.to_string();
                args.extend([
                    "-rc".into(),
                    "cqp".into(),
                    "-qp_i".into(),
                    qp.clone(),
                    "-qp_p".into(),
                    qp,
                ]);
            }
        }
        "qsv" => {
            args.extend(["-preset".into(), options.preset.clone()]);
            if options.rate_control == "bitrate" {
                args.extend(["-b:v".into(), format!("{}k", options.video_bitrate_kbps)]);
            } else {
                args.extend(["-global_quality".into(), options.quality.to_string()]);
            }
        }
        "vaapi" => {
            if options.rate_control == "bitrate" {
                args.extend(["-b:v".into(), format!("{}k", options.video_bitrate_kbps)]);
            } else {
                args.extend(["-qp".into(), options.quality.to_string()]);
            }
        }
        "videotoolbox" => {
            if options.rate_control == "bitrate" {
                args.extend(["-b:v".into(), format!("{}k", options.video_bitrate_kbps)]);
            } else {
                let vt_q = (100_i32 - i32::from(options.quality) * 2).clamp(1, 100);
                args.extend(["-q:v".into(), vt_q.to_string()]);
            }
            if options.preset == "quality" {
                args.extend(["-prio_speed".into(), "false".into()]);
            } else if options.preset == "speed" {
                args.extend(["-realtime".into(), "true".into()]);
            }
        }
        _ => {
            if options.rate_control == "lossless" {
                match options.codec.as_str() {
                    "h264" => args.extend(["-qp".into(), "0".into()]),
                    "hevc" => args.extend(["-x265-params".into(), "lossless=1".into()]),
                    "vp9" => args.extend(["-lossless".into(), "1".into()]),
                    _ => {}
                }
            } else if options.rate_control == "bitrate" {
                args.extend(["-b:v".into(), format!("{}k", options.video_bitrate_kbps)]);
            } else {
                args.extend(["-crf".into(), options.quality.to_string()]);
                if options.codec == "vp9" {
                    args.extend(["-b:v".into(), "0".into()]);
                }
            }
            if options.codec == "vp9" {
                args.extend(["-cpu-used".into(), options.preset.clone()]);
            } else {
                args.extend(["-preset".into(), options.preset.clone()]);
            }
            if options.tune != "none" && matches!(options.codec.as_str(), "h264" | "hevc") {
                args.extend(["-tune".into(), options.tune.clone()]);
            }
        }
    }

    let mut vf_filters = build_video_filter_chain(options, crop);
    if options.accelerator == "vaapi" {
        let upload_fmt =
            if options.pixel_format == "yuv420p10le" || options.encoder_profile == "main10" {
                "p010"
            } else {
                "nv12"
            };
        vf_filters.push(format!("format={upload_fmt},hwupload"));
    } else {
        let effective_pix_fmt = if options.pixel_format != "auto" {
            Some(options.pixel_format.as_str())
        } else if options.encoder_profile == "main10" && options.codec == "hevc" {
            Some("yuv420p10le")
        } else {
            None
        };
        if let Some(target_fmt) = effective_pix_fmt {
            let fmt = if options.accelerator != "cpu" && target_fmt == "yuv420p10le" {
                "p010le"
            } else {
                target_fmt
            };
            args.extend(["-pix_fmt".into(), fmt.to_owned()]);
        }
    }

    if !(options.rate_control == "lossless" && options.codec == "h264")
        && !(options.codec == "h264" && options.pixel_format == "yuv420p10le")
        && let Some(profile_flag) = resolve_profile_flag(
            &options.accelerator,
            &options.codec,
            &options.encoder_profile,
        )
    {
        args.extend(["-profile:v".into(), profile_flag.into()]);
    }
    if !vf_filters.is_empty() {
        args.extend(["-vf".into(), vf_filters.join(",")]);
    }
    if options.fps != "original" {
        args.extend(["-r".into(), options.fps.clone()]);
    }
    if options.fps_mode == "cfr" {
        args.extend(["-fps_mode".into(), "cfr".into()]);
    }
}

fn build_video_filter_chain(options: &TranscodeOptions, crop: Option<CropRect>) -> Vec<String> {
    let mut filters = Vec::new();
    match options.deinterlace.as_str() {
        "yadif" => filters.push("yadif=mode=0".into()),
        "bwdif" => filters.push("bwdif=mode=0".into()),
        _ => {}
    }
    if let Some(rect) = crop {
        filters.push(rect.to_ffmpeg_filter());
    }
    match options.deblock.as_str() {
        "weak" => filters.push("deblock=filter=weak:block=4".into()),
        "strong" => filters.push("deblock=filter=strong:block=4".into()),
        _ => {}
    }
    match options.denoise.as_str() {
        "light" => filters.push("hqdn3d=1.5:1.5:3:3".into()),
        "medium" => filters.push("hqdn3d=3:2:6:4".into()),
        "strong" => filters.push("hqdn3d=6:4:9:6".into()),
        _ => {}
    }
    if let Some(target_height) = match options.resolution.as_str() {
        "2160p" => Some(2160),
        "1440p" => Some(1440),
        "1080p" => Some(1080),
        "720p" => Some(720),
        "480p" => Some(480),
        _ => None,
    } {
        filters.push(format!("scale=-2:'min(ih,{target_height})':flags=lanczos"));
    }
    match options.sharpen.as_str() {
        "light" => filters.push("unsharp=5:5:0.4:5:5:0.0".into()),
        "medium" => filters.push("unsharp=5:5:0.8:5:5:0.0".into()),
        _ => {}
    }
    if options.grayscale {
        filters.push("hue=s=0".into());
    }
    filters
}

fn resolve_profile_flag<'a>(accelerator: &str, codec: &str, profile: &'a str) -> Option<&'a str> {
    if profile == "auto" {
        return None;
    }
    match (accelerator, codec, profile) {
        ("amf" | "vaapi", "h264", "baseline") => Some("constrained_baseline"),
        (_, "h264", "baseline" | "main" | "high") => Some(profile),
        (_, "hevc", "main" | "main10") => Some(profile),
        _ => None,
    }
}

fn append_audio_args(options: &TranscodeOptions, container: &str, args: &mut Vec<String>) {
    if options.audio_mode == "remove" {
        args.push("-an".into());
        return;
    }
    let effective_audio = match (container, options.audio_mode.as_str()) {
        ("webm", "copy" | "aac") => "opus",
        ("mp4" | "mov" | "m4v", "opus") => "aac",
        (_, mode) => mode,
    };
    args.extend([
        "-map".into(),
        "0:a?".into(),
        "-c:a".into(),
        match effective_audio {
            "aac" => "aac",
            "opus" => "libopus",
            _ => "copy",
        }
        .into(),
    ]);
    if effective_audio != "copy" {
        args.extend(["-b:a".into(), format!("{}k", options.audio_bitrate_kbps)]);
        match options.audio_channels.as_str() {
            "stereo" => args.extend(["-ac".into(), "2".into()]),
            "mono" => args.extend(["-ac".into(), "1".into()]),
            _ => {}
        }
        if let Some(loudnorm_filter) = resolve_loudnorm_filter(&options.audio_normalize_mode) {
            args.extend(["-af".into(), loudnorm_filter.into()]);
        }
    }
}

fn resolve_loudnorm_filter(mode: &str) -> Option<&'static str> {
    match mode {
        "ebu" => Some("loudnorm=I=-23:TP=-2:LRA=7"),
        "balanced" => Some("loudnorm=I=-16:TP=-1.5:LRA=11"),
        "web" => Some("loudnorm=I=-14:TP=-1:LRA=9"),
        _ => None,
    }
}

fn append_subtitle_args(options: &TranscodeOptions, container: &str, args: &mut Vec<String>) {
    if options.subtitle_mode == "remove" || matches!(container, "avi" | "flv") {
        args.push("-sn".into());
        return;
    }
    let subtitle_codec = if options.subtitle_mode == "copy" && container == "mkv" {
        "copy"
    } else {
        match container {
            "mp4" | "mov" | "m4v" => "mov_text",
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
    if container == "mkv" {
        args.extend(["-map".into(), "0:t?".into(), "-c:t".into(), "copy".into()]);
    }
}

fn append_metadata_and_mux_args(
    options: &TranscodeOptions,
    container: &str,
    args: &mut Vec<String>,
) {
    if options.preserve_metadata {
        args.extend([
            "-map_metadata".into(),
            "0".into(),
            "-map_chapters".into(),
            "0".into(),
        ]);
    } else {
        args.extend([
            "-map_metadata".into(),
            "-1".into(),
            "-map_chapters".into(),
            "-1".into(),
        ]);
    }
    if matches!(container, "mp4" | "mov" | "m4v") {
        args.extend(["-movflags".into(), "+faststart".into()]);
        if options.codec == "hevc" {
            args.extend(["-tag:v".into(), "hvc1".into()]);
        }
    }
}

/// Selects the first accessible render node without assuming a fixed GPU number.
pub(super) fn detect_vaapi_device(directory: &Path) -> std::io::Result<PathBuf> {
    let mut candidates = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_str().is_some_and(|name| {
            name.strip_prefix("renderD").is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
            })
        }) {
            candidates.push(entry.path());
        }
    }
    candidates.sort();
    candidates
        .into_iter()
        .find(|path| {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .is_ok()
        })
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "No accessible VAAPI render node found",
            )
        })
}

#[cfg(test)]
mod device_tests {
    use super::*;
    #[test]
    fn vaapi_discovery_handles_missing_default_node() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("card0"), b"")?;
        std::fs::write(dir.path().join("renderD130"), b"")?;
        std::fs::write(dir.path().join("renderD129"), b"")?;
        assert_eq!(
            detect_vaapi_device(dir.path())?,
            dir.path().join("renderD129")
        );
        std::fs::remove_file(dir.path().join("renderD129"))?;
        assert_eq!(
            detect_vaapi_device(dir.path())?,
            dir.path().join("renderD130")
        );
        Ok(())
    }
    #[test]
    fn vaapi_discovery_reports_missing_render_nodes() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(detect_vaapi_device(dir.path()).is_err());
        Ok(())
    }
}
