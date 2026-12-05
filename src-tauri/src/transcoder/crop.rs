//! Lightweight cross-platform black-bar (`cropdetect`) detection for video transcoding.

use crate::portable::output_path::ensure_rooted;
use crate::{ProcessRequest, ProcessRunner, ToolLocator};
use std::path::Path;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const CROPDETECT_TIMEOUT: Duration = Duration::from_secs(20);
const SAMPLE_OFFSETS_SECS: &[f64] = &[1.5, 8.0];
const MIN_CROP_DIMENSION: u32 = 64;
const MIN_BORDER_DELTA_PX: u32 = 4;

/// Even-aligned pixel rectangle (`crop=W:H:X:Y`) emitted to FFmpeg's video filter chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    /// Active picture width in pixels.
    pub width: u32,
    /// Active picture height in pixels.
    pub height: u32,
    /// Horizontal offset from the left edge in pixels.
    pub x: u32,
    /// Vertical offset from the top edge in pixels.
    pub y: u32,
}

impl CropRect {
    /// Formats this rectangle as an FFmpeg `crop` filter stage.
    #[must_use]
    pub fn to_ffmpeg_filter(self) -> String {
        format!("crop={}:{}:{}:{}", self.width, self.height, self.x, self.y)
    }
}

/// Builds cross-platform FFmpeg arguments to sample black borders using `cropdetect`.
#[must_use]
pub fn build_cropdetect_args(input: &Path, seek_seconds: f64) -> Vec<String> {
    vec![
        "-nostdin".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "info".into(),
        "-ss".into(),
        format!("{seek_seconds:.2}"),
        "-i".into(),
        ensure_rooted(input),
        "-an".into(),
        "-sn".into(),
        "-dn".into(),
        "-frames:v".into(),
        "12".into(),
        "-vf".into(),
        "cropdetect=limit=24:round=2:reset=0".into(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ]
}

/// Runs fast multi-point `cropdetect` sampling; returns `None` when no meaningful borders exist.
pub async fn detect_black_bars(
    locator: &dyn ToolLocator,
    runner: &dyn ProcessRunner,
    input: &Path,
    token: &CancellationToken,
) -> Option<CropRect> {
    let Ok(ffmpeg_path) = locator.ffmpeg_path() else {
        return None;
    };
    let mut combined_stderr = String::new();
    for &offset in SAMPLE_OFFSETS_SECS {
        if token.is_cancelled() {
            return None;
        }
        let mut request =
            ProcessRequest::new(ffmpeg_path.clone(), build_cropdetect_args(input, offset));
        request.timeout = Some(CROPDETECT_TIMEOUT);
        if let Ok(output) = runner.run(request, token.clone(), None).await {
            if !output.standard_error.is_empty() {
                combined_stderr.push_str(&output.standard_error);
                combined_stderr.push('\n');
            }
            if !output.standard_output.is_empty() {
                combined_stderr.push_str(&output.standard_output);
                combined_stderr.push('\n');
            }
        }
    }
    parse_cropdetect_output(&combined_stderr)
}

/// Parses FFmpeg `cropdetect` logs into a safe bounding-union rectangle with even alignment.
#[must_use]
pub fn parse_cropdetect_output(stderr: &str) -> Option<CropRect> {
    let source_dims = parse_source_dimensions(stderr);
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_right = 0_u32;
    let mut max_bottom = 0_u32;
    let mut found = false;

    for token in stderr.split_whitespace() {
        let Some(raw) = token.strip_prefix("crop=") else {
            continue;
        };
        let mut parts = raw.split(':');
        let (Some(w_s), Some(h_s), Some(x_s), Some(y_s)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if parts.next().is_some() {
            continue;
        }
        let (Ok(w), Ok(h), Ok(x_raw), Ok(y_raw)) = (
            w_s.parse::<u32>(),
            h_s.parse::<u32>(),
            x_s.parse::<i32>(),
            y_s.parse::<i32>(),
        ) else {
            continue;
        };
        if w < MIN_CROP_DIMENSION || h < MIN_CROP_DIMENSION {
            continue;
        }
        let x = u32::try_from(x_raw.max(0)).unwrap_or(0);
        let y = u32::try_from(y_raw.max(0)).unwrap_or(0);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_right = max_right.max(x.saturating_add(w));
        max_bottom = max_bottom.max(y.saturating_add(h));
        found = true;
    }

    if !found {
        return None;
    }

    let aligned_x = min_x & !1;
    let aligned_y = min_y & !1;
    let mut width = round_up_even(max_right.saturating_sub(aligned_x));
    let mut height = round_up_even(max_bottom.saturating_sub(aligned_y));

    if let Some((src_w, src_h)) = source_dims {
        width = width.min(src_w.saturating_sub(aligned_x) & !1);
        height = height.min(src_h.saturating_sub(aligned_y) & !1);
        if width.saturating_add(MIN_BORDER_DELTA_PX) >= src_w
            && height.saturating_add(MIN_BORDER_DELTA_PX) >= src_h
        {
            return None;
        }
    } else if aligned_x <= 2 && aligned_y <= 2 {
        return None;
    }

    if width < MIN_CROP_DIMENSION || height < MIN_CROP_DIMENSION {
        return None;
    }

    Some(CropRect {
        width,
        height,
        x: aligned_x,
        y: aligned_y,
    })
}

fn round_up_even(value: u32) -> u32 {
    if value.is_multiple_of(2) {
        value
    } else {
        value + 1
    }
}

fn parse_source_dimensions(stderr: &str) -> Option<(u32, u32)> {
    for line in stderr.lines() {
        if !line.contains("Video:") {
            continue;
        }
        for segment in line.split(',') {
            let candidate = segment.split_whitespace().next().unwrap_or("");
            let Some((w_str, h_str)) = candidate.split_once('x') else {
                continue;
            };
            if let (Ok(w), Ok(h)) = (w_str.parse::<u32>(), h_str.parse::<u32>())
                && w >= MIN_CROP_DIMENSION
                && h >= MIN_CROP_DIMENSION
            {
                return Some((w, h));
            }
        }
    }
    None
}
