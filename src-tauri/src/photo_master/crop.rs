//! Automatic black-border detection for images using `ImageMagick`.

use crate::portable::output_path::ensure_rooted;
use crate::{MelcoraError, ProcessRequest, ProcessRunner, Result, ToolLocator};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tracing::debug;

const CROP_PROBE_TIMEOUT: Duration = Duration::from_secs(20);
const MIN_BORDER_TRIM_PX: u32 = 2;

/// Cropping rectangle produced by black-border detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageCropRect {
    /// Cropped region width in pixels.
    pub width: u32,
    /// Cropped region height in pixels.
    pub height: u32,
    /// Horizontal offset from the left border.
    pub x: u32,
    /// Vertical offset from the top border.
    pub y: u32,
}

impl ImageCropRect {
    /// Formats the rectangle as ImageMagick `-crop` geometry (`WxH+X+Y`).
    #[must_use]
    pub fn to_geometry(self) -> String {
        format!("{}x{}+{}+{}", self.width, self.height, self.x, self.y)
    }
}

/// Parses `magick -auto-orient -alpha off -threshold 8% -format "%@|%w|%h" info:` output.
/// Rejects degenerate boxes (< 25% of source area dimensions) and no-op borders (< 2 px trimmed).
#[must_use]
pub fn parse_trim_probe_output(raw: &str) -> Option<ImageCropRect> {
    let line = raw
        .lines()
        .map(str::trim)
        .rfind(|entry| entry.contains('|'))?;
    let mut sections = line.split('|');
    let geom = sections.next()?.trim();
    let src_w: u32 = sections.next()?.trim().parse().ok()?;
    let src_h: u32 = sections.next()?.trim().parse().ok()?;
    if src_w < 8 || src_h < 8 {
        return None;
    }

    let (dims, offsets) = geom.split_once('+')?;
    let (w_str, h_str) = dims.split_once('x')?;
    let (x_str, y_str) = offsets.split_once('+')?;

    let w: u32 = w_str.parse().ok()?;
    let h: u32 = h_str.parse().ok()?;
    let x: u32 = x_str.parse().ok()?;
    let y: u32 = y_str.parse().ok()?;

    if w == 0 || h == 0 || x.saturating_add(w) > src_w || y.saturating_add(h) > src_h {
        return None;
    }
    if w < (src_w / 4).max(16) || h < (src_h / 4).max(16) {
        return None;
    }
    let trimmed_x = src_w.saturating_sub(w);
    let trimmed_y = src_h.saturating_sub(h);
    if trimmed_x < MIN_BORDER_TRIM_PX && trimmed_y < MIN_BORDER_TRIM_PX {
        return None;
    }

    Some(ImageCropRect {
        width: w,
        height: h,
        x,
        y,
    })
}

/// Probes an image via `magick` to find solid dark/black outer margins.
pub(crate) async fn detect_black_bars(
    locator: &dyn ToolLocator,
    runner: &dyn ProcessRunner,
    input_path: &std::path::Path,
    token: &CancellationToken,
) -> Result<Option<ImageCropRect>> {
    let Ok(magick_path) = locator.image_magick_path() else {
        return Ok(None);
    };

    let mut req = ProcessRequest::new(
        magick_path,
        vec![
            ensure_rooted(input_path),
            "-auto-orient".to_owned(),
            "-alpha".to_owned(),
            "off".to_owned(),
            "-threshold".to_owned(),
            "8%".to_owned(),
            "-format".to_owned(),
            "%@|%w|%h".to_owned(),
            "info:".to_owned(),
        ],
    );
    req.timeout = Some(CROP_PROBE_TIMEOUT);

    match runner.run_structured(req, token.clone()).await {
        Ok(out) if out.is_success() => Ok(parse_trim_probe_output(&out.standard_output)),
        Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
        Err(err) => {
            debug!(error = %err, file = %input_path.display(), "Black-border trim probe failed");
            Ok(None)
        }
        Ok(_) => Ok(None),
    }
}
