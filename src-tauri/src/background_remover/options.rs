//! Validated Background Remover options and argument builders for `rembg p` and `magick`.

use super::models::find_model_entry;
use crate::portable::output_path::ensure_rooted;
use crate::{MelcoraError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

const ALLOWED_OUTPUT_MODES: &[&str] = &["transparent", "solid", "customImage", "blur", "mask"];
const ALLOWED_FORMATS: &[&str] = &["png", "webp", "jpeg"];
const DEFAULT_MODEL: &str = "u2net";
const DEFAULT_BG_COLOR_HEX: &str = "#FFFFFF";
const DEFAULT_SUFFIX: &str = "_nobg";
const DEFAULT_QUALITY: u8 = 90;
const DEFAULT_PNG_COMPRESSION: u8 = 6;
const DEFAULT_BLUR_SIGMA: u8 = 16;
const DEFAULT_AF: u8 = 240;
const DEFAULT_AB: u8 = 10;
const DEFAULT_AE: u8 = 10;

/// Persisted batch options for the Background Remover tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BackgroundRemoverOptions {
    /// Curated `rembg` model identifier (`u2net`, `u2netp`, `isnet-anime`, `u2net_human_seg`, `birefnet-general-lite`).
    pub model: String,
    /// Output background mode: `"transparent"`, `"solid"`, `"customImage"`, `"blur"`, or `"mask"`.
    pub output_mode: String,
    /// Solid fill color in `#RRGGBB` format when `output_mode == "solid"`.
    pub bg_color_hex: String,
    /// Background image path when `output_mode == "customImage"`.
    pub bg_image_path: String,
    /// Gaussian blur sigma (`1..=60`) applied to the original background when `output_mode == "blur"`.
    pub bg_blur_sigma: u8,
    /// Output container format: `"png"`, `"webp"`, or `"jpeg"` (only when background is opaque).
    pub format: String,
    /// Lossy output quality (`1..=100`) used for `webp` and `jpeg` via ImageMagick.
    pub quality: u8,
    /// PNG zlib effort (`3`, `6`, or `9`) used when ImageMagick post-processes PNG output.
    pub png_compression: u8,
    /// Enables `rembg -a` alpha matting edge refinement.
    pub alpha_matting: bool,
    /// Foreground threshold (`-af`, `0..=255`, default `240`).
    pub alpha_matting_fg_threshold: u8,
    /// Background threshold (`-ab`, `0..=255`, default `10`).
    pub alpha_matting_bg_threshold: u8,
    /// Erode size (`-ae`, `0..=40`, default `10`).
    pub alpha_matting_erode_size: u8,
    /// Enables `rembg -ppm` morphological post-processing of the cutout mask.
    pub post_process_mask: bool,
    /// Target output directory (ignored when `save_alongside_original == true`).
    pub output_directory: String,
    /// Save outputs alongside each original file instead of a shared folder.
    pub save_alongside_original: bool,
    /// Optional filename suffix appended before the extension.
    pub suffix: String,
    /// Allow replacing existing files at the destination path.
    pub overwrite: bool,
}

impl Default for BackgroundRemoverOptions {
    fn default() -> Self {
        Self {
            model: DEFAULT_MODEL.to_owned(),
            output_mode: "transparent".to_owned(),
            bg_color_hex: DEFAULT_BG_COLOR_HEX.to_owned(),
            bg_image_path: String::new(),
            bg_blur_sigma: DEFAULT_BLUR_SIGMA,
            format: "png".to_owned(),
            quality: DEFAULT_QUALITY,
            png_compression: DEFAULT_PNG_COMPRESSION,
            alpha_matting: false,
            alpha_matting_fg_threshold: DEFAULT_AF,
            alpha_matting_bg_threshold: DEFAULT_AB,
            alpha_matting_erode_size: DEFAULT_AE,
            post_process_mask: false,
            output_directory: String::new(),
            save_alongside_original: false,
            suffix: DEFAULT_SUFFIX.to_owned(),
            overwrite: false,
        }
    }
}

impl BackgroundRemoverOptions {
    /// Clamps persisted settings to safe ranges and fixes incompatible combinations.
    pub fn sanitize(&mut self) {
        if find_model_entry(&self.model).is_none() {
            self.model = DEFAULT_MODEL.to_owned();
        }
        if !ALLOWED_OUTPUT_MODES.contains(&self.output_mode.as_str()) {
            self.output_mode = "transparent".to_owned();
        }
        match parse_hex_rgb(&self.bg_color_hex) {
            Ok((r, g, b)) => self.bg_color_hex = format!("#{r:02X}{g:02X}{b:02X}"),
            Err(_) => self.bg_color_hex = DEFAULT_BG_COLOR_HEX.to_owned(),
        }
        if !ALLOWED_FORMATS.contains(&self.format.as_str()) {
            self.format = "png".to_owned();
        }
        if self.output_mode == "transparent" && self.format == "jpeg" {
            self.format = "png".to_owned();
        }
        self.bg_blur_sigma = self.bg_blur_sigma.clamp(1, 60);
        self.quality = self.quality.clamp(1, 100);
        self.png_compression = match self.png_compression {
            0..=4 => 3,
            5..=7 => 6,
            _ => 9,
        };
        self.alpha_matting_erode_size = self.alpha_matting_erode_size.min(40);
        if self.alpha_matting_fg_threshold <= self.alpha_matting_bg_threshold {
            self.alpha_matting_fg_threshold = DEFAULT_AF;
            self.alpha_matting_bg_threshold = DEFAULT_AB;
        }
    }

    /// Validates options prior to starting a batch run.
    pub fn validate(&self) -> Result<()> {
        if find_model_entry(&self.model).is_none() {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported model: {}",
                self.model
            )));
        }
        if !ALLOWED_OUTPUT_MODES.contains(&self.output_mode.as_str()) {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported output mode: {}",
                self.output_mode
            )));
        }
        if !ALLOWED_FORMATS.contains(&self.format.as_str()) {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported output format: {}",
                self.format
            )));
        }
        if self.output_mode == "transparent" && self.format == "jpeg" {
            return Err(MelcoraError::InvalidInput(
                "JPEG does not support transparency. Choose PNG/WebP or a solid/image/blur background."
                    .to_owned(),
            ));
        }
        if self.output_mode == "solid" {
            parse_hex_rgb(&self.bg_color_hex)?;
        }
        if self.output_mode == "customImage" {
            let trimmed = self.bg_image_path.trim();
            if trimmed.is_empty() || !Path::new(trimmed).is_file() {
                return Err(MelcoraError::InvalidInput(
                    "Choose an existing background image file".to_owned(),
                ));
            }
        }
        if !(1..=60).contains(&self.bg_blur_sigma) {
            return Err(MelcoraError::InvalidInput(
                "Blur strength must be between 1 and 60".to_owned(),
            ));
        }
        if !(1..=100).contains(&self.quality) {
            return Err(MelcoraError::InvalidInput(
                "Output quality must be between 1 and 100".to_owned(),
            ));
        }
        if !matches!(self.png_compression, 3 | 6 | 9) {
            return Err(MelcoraError::InvalidInput(
                "PNG compression level must be 3, 6, or 9".to_owned(),
            ));
        }
        if self.alpha_matting_erode_size > 40 {
            return Err(MelcoraError::InvalidInput(
                "Alpha matting erode size must be between 0 and 40".to_owned(),
            ));
        }
        if self.alpha_matting && self.alpha_matting_fg_threshold <= self.alpha_matting_bg_threshold
        {
            return Err(MelcoraError::InvalidInput(
                "Alpha matting foreground threshold must be greater than background threshold"
                    .to_owned(),
            ));
        }
        if !self.save_alongside_original && self.output_directory.trim().is_empty() {
            return Err(MelcoraError::InvalidInput(
                "Select an output folder or save alongside originals".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Parses `#RGB`, `RGB`, `#RRGGBB`, or `RRGGBB` into `(r, g, b)`.
pub fn parse_hex_rgb(raw: &str) -> Result<(u8, u8, u8)> {
    let trimmed = raw.trim().trim_start_matches('#');
    let bytes = trimmed.as_bytes();
    let expanded = match bytes {
        [r, g, b] if bytes.iter().all(u8::is_ascii_hexdigit) => {
            let mut out = String::with_capacity(6);
            for nibble in [*r, *g, *b] {
                let ch = char::from(nibble);
                out.push(ch);
                out.push(ch);
            }
            out
        }
        _ if bytes.len() == 6 && bytes.iter().all(u8::is_ascii_hexdigit) => trimmed.to_owned(),
        _ => {
            return Err(MelcoraError::InvalidInput(format!(
                "Invalid background color hex: '{raw}'"
            )));
        }
    };
    let r = u8::from_str_radix(&expanded[0..2], 16)
        .map_err(|_| MelcoraError::InvalidInput(format!("Invalid red channel in '{raw}'")))?;
    let g = u8::from_str_radix(&expanded[2..4], 16)
        .map_err(|_| MelcoraError::InvalidInput(format!("Invalid green channel in '{raw}'")))?;
    let b = u8::from_str_radix(&expanded[4..6], 16)
        .map_err(|_| MelcoraError::InvalidInput(format!("Invalid blue channel in '{raw}'")))?;
    Ok((r, g, b))
}

/// Resolves the output file extension without a leading dot.
#[must_use]
pub fn resolve_output_extension(format: &str) -> &'static str {
    match format {
        "webp" => "webp",
        "jpeg" => "jpg",
        _ => "png",
    }
}

/// Returns whether ImageMagick post-processing is needed after `rembg p`.
#[must_use]
pub fn needs_magick_postprocess(options: &BackgroundRemoverOptions) -> bool {
    matches!(options.output_mode.as_str(), "customImage" | "blur") || options.format != "png"
}

/// Builds argv for batch `rembg p` execution without manual quoting.
pub fn build_rembg_args(
    options: &BackgroundRemoverOptions,
    staged_input_dir: &Path,
    staged_output_dir: &Path,
) -> Result<Vec<String>> {
    let mut args = vec!["p".to_owned(), "-m".to_owned(), options.model.clone()];
    if options.alpha_matting {
        args.push("-a".to_owned());
        args.push("-af".to_owned());
        args.push(options.alpha_matting_fg_threshold.to_string());
        args.push("-ab".to_owned());
        args.push(options.alpha_matting_bg_threshold.to_string());
        args.push("-ae".to_owned());
        args.push(options.alpha_matting_erode_size.to_string());
    }
    if options.post_process_mask {
        args.push("-ppm".to_owned());
    }
    if options.output_mode == "mask" {
        args.push("-om".to_owned());
    } else if options.output_mode == "solid" && options.format == "png" {
        let (r, g, b) = parse_hex_rgb(&options.bg_color_hex)?;
        args.push("-bgc".to_owned());
        args.push(r.to_string());
        args.push(g.to_string());
        args.push(b.to_string());
        args.push("255".to_owned());
    }
    args.push(ensure_rooted(staged_input_dir));
    args.push(ensure_rooted(staged_output_dir));
    Ok(args)
}

/// Builds argv for `magick` compositing and format conversion after `rembg p`.
pub fn build_magick_compose_args(
    options: &BackgroundRemoverOptions,
    original_input: &Path,
    cutout_png: &Path,
    temp_output: &Path,
    cutout_size: Option<(u32, u32)>,
) -> Result<Vec<String>> {
    let mut args = Vec::new();
    match options.output_mode.as_str() {
        "customImage" => {
            let (width, height) = cutout_size.ok_or_else(|| {
                MelcoraError::InvalidInput("Missing cutout dimensions for image compositing".into())
            })?;
            let dim = format!("{width}x{height}");
            let bg_path = Path::new(options.bg_image_path.trim());
            args.push(ensure_rooted(bg_path));
            args.push("-auto-orient".to_owned());
            args.push("-resize".to_owned());
            args.push(format!("{dim}^"));
            args.push("-gravity".to_owned());
            args.push("center".to_owned());
            args.push("-extent".to_owned());
            args.push(dim);
            args.push(ensure_rooted(cutout_png));
            args.push("-gravity".to_owned());
            args.push("center".to_owned());
            args.push("-composite".to_owned());
            if options.format == "jpeg" {
                args.push("-background".to_owned());
                args.push("#000000".to_owned());
                args.push("-alpha".to_owned());
                args.push("remove".to_owned());
                args.push("-alpha".to_owned());
                args.push("off".to_owned());
            }
        }
        "blur" => {
            let (width, height) = cutout_size.ok_or_else(|| {
                MelcoraError::InvalidInput("Missing cutout dimensions for blur compositing".into())
            })?;
            args.push(ensure_rooted(original_input));
            args.push("-auto-orient".to_owned());
            args.push("-resize".to_owned());
            args.push(format!("{width}x{height}!"));
            args.push("-blur".to_owned());
            args.push(format!("0x{}", options.bg_blur_sigma));
            args.push(ensure_rooted(cutout_png));
            args.push("-gravity".to_owned());
            args.push("center".to_owned());
            args.push("-composite".to_owned());
        }
        "solid" => {
            let (r, g, b) = parse_hex_rgb(&options.bg_color_hex)?;
            args.push(ensure_rooted(cutout_png));
            args.push("-background".to_owned());
            args.push(format!("#{r:02X}{g:02X}{b:02X}"));
            args.push("-alpha".to_owned());
            args.push("remove".to_owned());
            args.push("-alpha".to_owned());
            args.push("off".to_owned());
        }
        "mask" if options.format == "jpeg" => {
            args.push(ensure_rooted(cutout_png));
            args.push("-background".to_owned());
            args.push("#000000".to_owned());
            args.push("-alpha".to_owned());
            args.push("remove".to_owned());
            args.push("-alpha".to_owned());
            args.push("off".to_owned());
        }
        _ => {
            args.push(ensure_rooted(cutout_png));
        }
    }
    append_encode_args(options, &mut args);
    args.push(ensure_rooted(temp_output));
    Ok(args)
}

fn append_encode_args(options: &BackgroundRemoverOptions, args: &mut Vec<String>) {
    match options.format.as_str() {
        "webp" => {
            if options.quality >= 100 {
                args.push("-define".to_owned());
                args.push("webp:lossless=true".to_owned());
            } else {
                args.push("-quality".to_owned());
                args.push(options.quality.to_string());
            }
        }
        "jpeg" => {
            args.push("-quality".to_owned());
            args.push(options.quality.to_string());
        }
        _ => {
            args.push("-define".to_owned());
            args.push(format!("png:compression-level={}", options.png_compression));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parser_supports_short_and_long_formats() -> Result<()> {
        assert_eq!(parse_hex_rgb("#fff")?, (255, 255, 255));
        assert_eq!(parse_hex_rgb("1a2B3c")?, (0x1a, 0x2b, 0x3c));
        assert!(parse_hex_rgb("#12").is_err());
        assert!(parse_hex_rgb("#zzzzzz").is_err());
        Ok(())
    }

    #[test]
    fn sanitize_fixes_jpeg_with_transparency_and_invalid_values() {
        let mut opts = BackgroundRemoverOptions {
            model: "invalid".to_owned(),
            output_mode: "transparent".to_owned(),
            format: "jpeg".to_owned(),
            bg_color_hex: "nope".to_owned(),
            bg_blur_sigma: 200,
            png_compression: 4,
            alpha_matting_erode_size: 99,
            ..Default::default()
        };
        opts.sanitize();
        assert_eq!(opts.model, "u2net");
        assert_eq!(opts.format, "png");
        assert_eq!(opts.bg_color_hex, "#FFFFFF");
        assert_eq!(opts.bg_blur_sigma, 60);
        assert_eq!(opts.png_compression, 3);
        assert_eq!(opts.alpha_matting_erode_size, 40);
    }

    #[test]
    fn rembg_args_match_expected_flags_per_mode() -> Result<()> {
        let opts = BackgroundRemoverOptions {
            model: "isnet-anime".to_owned(),
            output_mode: "solid".to_owned(),
            bg_color_hex: "#102030".to_owned(),
            format: "png".to_owned(),
            alpha_matting: true,
            alpha_matting_fg_threshold: 230,
            alpha_matting_bg_threshold: 15,
            alpha_matting_erode_size: 8,
            post_process_mask: true,
            output_directory: "/tmp/out".to_owned(),
            ..Default::default()
        };
        let args = build_rembg_args(&opts, Path::new("/tmp/in"), Path::new("/tmp/out"))?;
        assert_eq!(
            &args[..args.len() - 2],
            &[
                "p",
                "-m",
                "isnet-anime",
                "-a",
                "-af",
                "230",
                "-ab",
                "15",
                "-ae",
                "8",
                "-ppm",
                "-bgc",
                "16",
                "32",
                "48",
                "255"
            ]
        );
        assert!(!needs_magick_postprocess(&opts));

        let mask_opts = BackgroundRemoverOptions {
            output_mode: "mask".to_owned(),
            output_directory: "/tmp/out".to_owned(),
            ..Default::default()
        };
        let mask_args = build_rembg_args(&mask_opts, Path::new("/tmp/in"), Path::new("/tmp/out"))?;
        assert!(mask_args.contains(&"-om".to_owned()));
        assert!(!needs_magick_postprocess(&mask_opts));
        Ok(())
    }

    #[test]
    fn magick_compose_args_cover_blur_solid_and_custom_image() -> Result<()> {
        let blur = BackgroundRemoverOptions {
            output_mode: "blur".to_owned(),
            bg_blur_sigma: 22,
            format: "jpeg".to_owned(),
            quality: 88,
            output_directory: "/tmp/out".to_owned(),
            ..Default::default()
        };
        assert!(needs_magick_postprocess(&blur));
        let args = build_magick_compose_args(
            &blur,
            Path::new("/tmp/src.jpg"),
            Path::new("/tmp/cut.png"),
            Path::new("/tmp/out.tmp.jpg"),
            Some((1200, 800)),
        )?;
        assert!(args.contains(&"1200x800!".to_owned()));
        assert!(args.contains(&"0x22".to_owned()));
        assert!(args.contains(&"88".to_owned()));

        let solid_webp = BackgroundRemoverOptions {
            output_mode: "solid".to_owned(),
            bg_color_hex: "#00ff00".to_owned(),
            format: "webp".to_owned(),
            quality: 100,
            output_directory: "/tmp/out".to_owned(),
            ..Default::default()
        };
        let args = build_magick_compose_args(
            &solid_webp,
            Path::new("/tmp/src.png"),
            Path::new("/tmp/cut.png"),
            Path::new("/tmp/out.tmp.webp"),
            None,
        )?;
        assert!(args.contains(&"#00FF00".to_owned()));
        assert!(args.contains(&"webp:lossless=true".to_owned()));

        let custom_jpg = BackgroundRemoverOptions {
            output_mode: "customImage".to_owned(),
            bg_image_path: "/tmp/bg.png".to_owned(),
            format: "jpeg".to_owned(),
            quality: 85,
            output_directory: "/tmp/out".to_owned(),
            ..Default::default()
        };
        let custom_args = build_magick_compose_args(
            &custom_jpg,
            Path::new("/tmp/src.png"),
            Path::new("/tmp/cut.png"),
            Path::new("/tmp/out.tmp.jpg"),
            Some((800, 600)),
        )?;
        assert!(custom_args.contains(&"remove".to_owned()));
        assert!(custom_args.contains(&"off".to_owned()));
        Ok(())
    }

    #[test]
    fn alpha_matting_rejects_inverted_thresholds_and_sanitize_resets() {
        let mut opts = BackgroundRemoverOptions {
            alpha_matting: true,
            alpha_matting_fg_threshold: 50,
            alpha_matting_bg_threshold: 100,
            output_directory: "/tmp/out".to_owned(),
            ..Default::default()
        };
        assert!(opts.validate().is_err());
        opts.sanitize();
        assert!(opts.alpha_matting_fg_threshold > opts.alpha_matting_bg_threshold);
        assert!(opts.validate().is_ok());
    }
}
