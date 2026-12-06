# Photo Master Guide

**Photo Master** is designed for batch image preparation: trimming black borders, resizing dimensions, and compressing to a chosen quality or target file size. Every stage is **independent** — you can resize with no compression, compress without resizing, or apply different settings to different photos in the same queue.

---

## Per-file settings in a single batch

By default, the right panel edits **Global** settings used by every file without a custom profile. To customize specific images:

1. Select one or more files in the left queue (`Click`, `Shift`, `Ctrl/Cmd+A`).
2. Switch the scope bar above the tabs to **Selected (N)**.
3. Any edits now apply **only to the selected files**, marked with a `★` badge in the queue.
4. Click **Reset (N)** or use the right-click context menu to revert selected files back to global defaults.

> [!TIP]
> Each queue row badge always displays the actual pipeline for that file (e.g. `WEBP · 1920w · ≤500 KB` or `★ PNG · Trim · Lossless`).

---

## Geometry: border trim & resizing

### Remove black bars
- Detects solid dark outer borders (such as widescreen letterbox bars or dark margins on screenshots) and trims them before resizing and compression.
- Includes a safeguard against accidentally trimming uniformly dark night photos.

### Resize modes
- **Keep original** — preserves source pixel dimensions.
- **By width / By height** — constrains one side while scaling the other proportionally.
- **Fit within box** — shrinks the image to fit inside `Width × Height` while preserving aspect ratio.
- **Fill (crop edges)** — scales the image to cover the entire `Width × Height` box without empty margins, keeping the center and trimming overflowing outer edges (ideal for square avatars `1:1` or exact `16:9` / `9:16` frames).
- **Percentage** — scales by `5%` to `400%` of the original size.

### Upscale guard & resampling filter
- **Do not upscale smaller** — prevents enlarging images that are already smaller than the target pixel dimensions.
- **Resampling filter**:
  - **Auto (Lanczos)** — sharp reference resampling for photos and UI screenshots.
  - **Mitchell** — smoother scaling with fewer ringing halos on sharp edges.
  - **Nearest (Pixel art)** — preserves crisp pixel grid edges without blurring.

---

## Format & compression

### Compression modes
- **No compression** — uses **100% lossless** encoding for **PNG**, **WebP**, and **BMP**. For **JPEG** (inherently lossy by standard), re-encoding after geometry/metadata edits uses max quality `100` (`4:4:4`), while untouched original-format files are copied directly **without re-encoding**.
- **By quality** — explicit quality (`1–100%`) for WebP/JPEG/AVIF, or lossless `zlib` effort (`3 / 6 / 9`) for PNG (where `9` gives the smallest file with identical pixels).
- **Target size** — target file size in **KB** or **MB**:
  - For **WebP**, **JPEG**, and **AVIF**, a binary search finds the highest quality that fits within the target size (never dropping below **Min quality floor**).
  - For **PNG**, lossless max compression (`9`) is tried first, followed by palette quantization (`256 → 16` colors) if needed. For tight photo size targets, **WebP** or **JPEG** works best.

### Metadata & color
- **Strip EXIF / GPS metadata** — removes location coordinates, camera serial numbers, and auxiliary tags for privacy and smaller files.
- **Preserve ICC color profile** — retains embedded color profiles (such as sRGB or Display P3) so colors remain accurate.

---

## Output & concurrency

- **Save alongside original** — writes processed files next to each source image.
- **Filename suffix** — appended before the extension (e.g., `_photo`) to keep originals untouched.
- **Allow overwriting existing files** — when disabled, existing files are never overwritten (`_1`, `_2`, ...).
- **Concurrent files (`1–4`)** — `2` is balanced for multi-pass target-size fitting and large photos.
