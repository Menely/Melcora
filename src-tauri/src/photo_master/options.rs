//! Validated Photo Master batch image options and `magick` argument builders.

use crate::portable::output_path::ensure_rooted;
use crate::{MelcoraError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

use super::crop::ImageCropRect;

const DEFAULT_WIDTH: u32 = 1920;
const DEFAULT_HEIGHT: u32 = 1080;
const DEFAULT_SCALE_PERCENT: u16 = 50;
const DEFAULT_QUALITY: u8 = 85;
const DEFAULT_PNG_COMPRESSION: u8 = 6;
const DEFAULT_TARGET_SIZE_KB: u32 = 500;
const DEFAULT_MIN_QUALITY: u8 = 25;
const DEFAULT_SUFFIX: &str = "_photo";

const ALLOWED_FORMATS: &[&str] = &["original", "webp", "jpeg", "png", "avif"];
const ALLOWED_RESIZE_MODES: &[&str] = &["none", "width", "height", "fit", "cover", "percent"];
const ALLOWED_RESIZE_FILTERS: &[&str] = &["auto", "lanczos", "mitchell", "point"];
const ALLOWED_COMPRESSION_MODES: &[&str] = &["none", "quality", "targetSize"];

/// Persisted and per-file batch image processing options for Photo Master.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoMasterOptions {
    /// Output format: `"original"`, `"webp"`, `"jpeg"`, `"png"`, or `"avif"`.
    pub format: String,
    /// Compression strategy: `"none"`, `"quality"`, or `"targetSize"`.
    pub compression_mode: String,
    /// Lossy output quality (`1..=100`) when `compression_mode == "quality"`.
    pub quality: u8,
    /// Lossless PNG zlib effort (`3`, `6`, or `9`).
    pub png_compression: u8,
    /// Target output file size in KiB (`10..=102400`) when `compression_mode == "targetSize"`.
    pub target_size_kb: u32,
    /// Minimum allowed quality floor (`10..=90`) during target-size binary search.
    pub min_quality: u8,
    /// Automatically detects and trims black outer borders.
    pub crop_black_bars: bool,
    /// Resize mode: `"none"`, `"width"`, `"height"`, `"fit"`, `"cover"`, or `"percent"`.
    pub resize_mode: String,
    /// Target width in pixels (`16..=16384`).
    pub width: u32,
    /// Target height in pixels (`16..=16384`).
    pub height: u32,
    /// Percentage scaling factor (`5..=400`) when `resize_mode == "percent"`.
    pub scale_percent: u16,
    /// Avoid upscaling images smaller than target pixel dimensions.
    pub without_enlargement: bool,
    /// Resampling kernel: `"auto"`, `"lanczos"`, `"mitchell"`, or `"point"`.
    pub resize_filter: String,
    /// Strip EXIF/XMP/GPS metadata from the output file.
    pub strip_metadata: bool,
    /// Keep ICC color profile when stripping metadata.
    pub preserve_icc: bool,
    /// Target output directory (unused when `save_alongside_original == true`).
    pub output_directory: String,
    /// Save outputs alongside each source file instead of a shared folder.
    pub save_alongside_original: bool,
    /// Optional filename suffix appended before the extension.
    pub suffix: String,
    /// Allow overwriting existing files at the resolved output path.
    pub overwrite: bool,
    /// Maximum concurrent image jobs (`1..=4`).
    pub max_concurrent: usize,
}

impl Default for PhotoMasterOptions {
    fn default() -> Self {
        Self {
            format: "original".to_owned(),
            compression_mode: "none".to_owned(),
            quality: DEFAULT_QUALITY,
            png_compression: DEFAULT_PNG_COMPRESSION,
            target_size_kb: DEFAULT_TARGET_SIZE_KB,
            min_quality: DEFAULT_MIN_QUALITY,
            crop_black_bars: false,
            resize_mode: "none".to_owned(),
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            scale_percent: DEFAULT_SCALE_PERCENT,
            without_enlargement: true,
            resize_filter: "auto".to_owned(),
            strip_metadata: false,
            preserve_icc: true,
            output_directory: String::new(),
            save_alongside_original: false,
            suffix: DEFAULT_SUFFIX.to_owned(),
            overwrite: false,
            max_concurrent: 2,
        }
    }
}

/// Optional encode overrides used for intermediate and target-size passes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MagickEncodeOverride {
    /// Explicit quality value (`1..=100`) overriding `options.quality`.
    pub quality: Option<u8>,
    /// Explicit palette quantization (`-colors`) for PNG target-size fitting.
    pub png_colors: Option<u16>,
    /// Force maximum PNG zlib effort (`9`).
    pub png_max_zlib: bool,
}

impl PhotoMasterOptions {
    /// Clamps persisted or deserialized values into safe operating ranges.
    pub fn sanitize(&mut self) {
        if !ALLOWED_FORMATS.contains(&self.format.as_str()) {
            self.format = "original".to_owned();
        }
        if !ALLOWED_COMPRESSION_MODES.contains(&self.compression_mode.as_str()) {
            self.compression_mode = "none".to_owned();
        }
        if !ALLOWED_RESIZE_MODES.contains(&self.resize_mode.as_str()) {
            self.resize_mode = "none".to_owned();
        }
        if !ALLOWED_RESIZE_FILTERS.contains(&self.resize_filter.as_str()) {
            self.resize_filter = "auto".to_owned();
        }
        self.quality = self.quality.clamp(1, 100);
        self.png_compression = match self.png_compression {
            0..=4 => 3,
            5..=7 => 6,
            _ => 9,
        };
        self.target_size_kb = self.target_size_kb.clamp(10, 102_400);
        self.min_quality = self.min_quality.clamp(10, 90);
        self.width = self.width.clamp(16, 16_384);
        self.height = self.height.clamp(16, 16_384);
        self.scale_percent = self.scale_percent.clamp(5, 400);
        self.max_concurrent = self.max_concurrent.clamp(1, 4);
    }

    /// Validates options prior to batch execution.
    pub fn validate(&self) -> Result<()> {
        if !ALLOWED_FORMATS.contains(&self.format.as_str()) {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported output format: {}",
                self.format
            )));
        }
        if !ALLOWED_COMPRESSION_MODES.contains(&self.compression_mode.as_str()) {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported compression mode: {}",
                self.compression_mode
            )));
        }
        if !ALLOWED_RESIZE_MODES.contains(&self.resize_mode.as_str()) {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported resize mode: {}",
                self.resize_mode
            )));
        }
        if !ALLOWED_RESIZE_FILTERS.contains(&self.resize_filter.as_str()) {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported resize filter: {}",
                self.resize_filter
            )));
        }
        if !(1..=100).contains(&self.quality) {
            return Err(MelcoraError::InvalidInput(
                "Image quality must be between 1 and 100".into(),
            ));
        }
        if !matches!(self.png_compression, 3 | 6 | 9) {
            return Err(MelcoraError::InvalidInput(
                "PNG compression level must be 3, 6, or 9".into(),
            ));
        }
        if !(10..=102_400).contains(&self.target_size_kb) {
            return Err(MelcoraError::InvalidInput(
                "Target size must be between 10 KB and 102400 KB".into(),
            ));
        }
        if !(10..=90).contains(&self.min_quality) {
            return Err(MelcoraError::InvalidInput(
                "Minimum quality floor must be between 10 and 90".into(),
            ));
        }
        if !(16..=16_384).contains(&self.width) || !(16..=16_384).contains(&self.height) {
            return Err(MelcoraError::InvalidInput(
                "Target dimensions must be between 16 and 16384 px".into(),
            ));
        }
        if !(5..=400).contains(&self.scale_percent) {
            return Err(MelcoraError::InvalidInput(
                "Scale percentage must be between 5% and 400%".into(),
            ));
        }
        if !self.save_alongside_original && self.output_directory.trim().is_empty() {
            return Err(MelcoraError::InvalidInput(
                "Select an output folder or save alongside originals".into(),
            ));
        }
        if !(1..=4).contains(&self.max_concurrent) {
            return Err(MelcoraError::InvalidInput(
                "Concurrency must be between 1 and 4".into(),
            ));
        }
        Ok(())
    }
}

/// Resolves the output extension without leading dot for the target image.
#[must_use]
pub fn resolve_output_extension(format: &str, input_path: &Path) -> String {
    match format {
        "webp" => "webp".to_owned(),
        "jpeg" => "jpg".to_owned(),
        "png" => "png".to_owned(),
        "avif" => "avif".to_owned(),
        _ => input_path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::trim)
            .filter(|ext| !ext.is_empty())
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "png".to_owned()),
    }
}

/// Returns the canonical upper-case format family (`"JPEG"`, `"WEBP"`, `"PNG"`, `"AVIF"`, ...).
#[must_use]
pub fn canonical_format_family(ext: &str) -> String {
    let upper = ext.trim().to_ascii_uppercase();
    if upper == "JPEG" {
        "JPG".to_owned()
    } else {
        upper
    }
}

/// Returns whether source image can be copied byte-for-byte without `magick` re-encoding.
#[must_use]
pub fn can_copy_untouched(
    options: &PhotoMasterOptions,
    input_path: &Path,
    detected_crop: Option<ImageCropRect>,
) -> bool {
    let source_ext = input_path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let target_ext = resolve_output_extension(&options.format, input_path);
    let same_format = options.format == "original"
        || canonical_format_family(&source_ext) == canonical_format_family(&target_ext);

    same_format
        && options.compression_mode == "none"
        && options.resize_mode == "none"
        && detected_crop.is_none()
        && !options.strip_metadata
}

/// Builds `magick` arguments for geometry/metadata preparation (into an intermediate lossless file).
#[must_use]
pub fn build_prepare_arguments(
    options: &PhotoMasterOptions,
    input_path: &Path,
    intermediate_output: &Path,
    detected_crop: Option<ImageCropRect>,
) -> Vec<String> {
    let mut args = vec!["-monitor".to_owned(), ensure_rooted(input_path)];
    append_geometry_and_metadata_args(options, detected_crop, &mut args);
    args.push(ensure_rooted(intermediate_output));
    args
}

/// Builds `magick` arguments from an input (or prepared intermediate) to final destination.
/// `target_extension` specifies the resolved output container extension (e.g., `"jpg"`, `"webp"`).
#[must_use]
pub fn build_arguments(
    options: &PhotoMasterOptions,
    encode_source_path: &Path,
    output_path: &Path,
    target_extension: &str,
    detected_crop: Option<ImageCropRect>,
    apply_geometry_and_metadata: bool,
    encode_override: MagickEncodeOverride,
) -> Vec<String> {
    let mut args = vec!["-monitor".to_owned(), ensure_rooted(encode_source_path)];
    if apply_geometry_and_metadata {
        append_geometry_and_metadata_args(options, detected_crop, &mut args);
    }

    let family = canonical_format_family(target_extension);
    append_compression_args(options, &family, encode_override, &mut args);
    args.push(ensure_rooted(output_path));
    args
}

fn append_geometry_and_metadata_args(
    options: &PhotoMasterOptions,
    detected_crop: Option<ImageCropRect>,
    args: &mut Vec<String>,
) {
    args.push("-auto-orient".to_owned());

    if let Some(crop) = detected_crop {
        args.push("-crop".to_owned());
        args.push(crop.to_geometry());
        args.push("+repage".to_owned());
    }

    if let Some(geometry) = resize_geometry(options) {
        args.push("-filter".to_owned());
        args.push(resolve_filter_name(&options.resize_filter).to_owned());

        if options.resize_mode == "cover" {
            args.push("-resize".to_owned());
            args.push(format!("{geometry}^"));
            args.push("-gravity".to_owned());
            args.push("center".to_owned());
            args.push("-extent".to_owned());
            args.push(format!("{}x{}", options.width, options.height));
        } else {
            args.push("-resize".to_owned());
            args.push(geometry);
        }
    }

    if options.strip_metadata {
        if options.preserve_icc {
            args.push("+profile".to_owned());
            args.push("!icc,*".to_owned());
        } else {
            args.push("-strip".to_owned());
        }
    }
}

fn append_compression_args(
    options: &PhotoMasterOptions,
    family: &str,
    encode_override: MagickEncodeOverride,
    args: &mut Vec<String>,
) {
    if let Some(colors) = encode_override.png_colors
        && family == "PNG"
    {
        args.push("-colors".to_owned());
        args.push(colors.to_string());
    }

    if family == "PNG" {
        let level = if encode_override.png_max_zlib || options.compression_mode == "targetSize" {
            9
        } else if options.compression_mode == "quality" {
            options.png_compression
        } else {
            // Fast lossless deflate without altering pixel values.
            3
        };
        args.push("-define".to_owned());
        args.push(format!("png:compression-level={level}"));
        return;
    }

    if matches!(family, "BMP" | "TGA" | "ICO") {
        return;
    }

    if let Some(quality) = encode_override.quality {
        args.push("-quality".to_owned());
        args.push(quality.clamp(1, 100).to_string());
        return;
    }

    match options.compression_mode.as_str() {
        "none" => match family {
            "WEBP" => {
                args.push("-define".to_owned());
                args.push("webp:lossless=true".to_owned());
                args.push("-quality".to_owned());
                args.push("100".to_owned());
            }
            "JPG" => {
                args.push("-sampling-factor".to_owned());
                args.push("4:4:4".to_owned());
                args.push("-quality".to_owned());
                args.push("100".to_owned());
            }
            "AVIF" => {
                args.push("-define".to_owned());
                args.push("heic:lossless=true".to_owned());
                args.push("-quality".to_owned());
                args.push("100".to_owned());
            }
            _ => {
                args.push("-quality".to_owned());
                args.push("100".to_owned());
            }
        },
        "quality" => {
            args.push("-quality".to_owned());
            args.push(options.quality.clamp(1, 100).to_string());
        }
        "targetSize" => {
            args.push("-quality".to_owned());
            args.push(options.min_quality.clamp(10, 90).to_string());
        }
        _ => {}
    }
}

fn resolve_filter_name(filter: &str) -> &'static str {
    match filter {
        "mitchell" => "Mitchell",
        "point" => "Point",
        _ => "Lanczos",
    }
}

fn resize_geometry(options: &PhotoMasterOptions) -> Option<String> {
    let guard = if options.without_enlargement { ">" } else { "" };
    match options.resize_mode.as_str() {
        "width" => Some(format!("{}{guard}", options.width)),
        "height" => Some(format!("x{}{guard}", options.height)),
        "fit" => Some(format!("{}x{}{guard}", options.width, options.height)),
        "cover" => Some(format!("{}x{}", options.width, options.height)),
        "percent" => Some(format!("{}%", options.scale_percent)),
        _ => None,
    }
}
