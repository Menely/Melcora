# Extractor Reference Guide

> The Extractor inspects media containers (`MKV`, `MP4`, `MOV`, `WebM`, `TS`, etc.) with `ffprobe` and demuxes selected video streams, audio tracks, subtitles, and embedded fonts/attachments without re-encoding (`FFmpeg`), keeping original quality bit-for-bit.

---

## Workflow Overview

| Step | Action |
|---|---|
| 1 | Add media files or folders — internal streams are probed automatically via `ffprobe` |
| 2 | Check individual tracks in **Tree** or configure automatic rules under **Tracks** |
| 3 | Choose container wrapping vs raw streams and folder structure under **Settings** |
| 4 | Select an output folder (or **Save alongside original**) and run extraction |

---

## 1. Stream Tree, Files & Extraction Plan

### Stream Tree

- Expands each container into its internal video streams, audio tracks, subtitles, and attachments (`.ttf`/`.otf` fonts, cover art).
- Displays codec, language tag, stream resolution/channels, track title, and stream index.
- Quick row actions let you toggle all visible tracks in a file, isolate a single track, or immediately extract one track on the spot.

### Files Queue & Extraction Plan

- **Files** lists all loaded containers with selected/visible track counters.
- **Extraction Plan** in the right sidebar totals selected streams by kind and previews their output format (`RAW` vs `MP4` / `M4A` / `MKS`).

---

## 2. "Tracks" Tab (Stream Types & Rule Filters)

### Stream Kind Toggles

- **Video streams**, **Audio tracks**, **Subtitles**, and **Attachments (fonts)** show or hide stream categories across the tree and control what gets included.

### Automatic Filter Rules

- Beneath each enabled stream type, dropdown filters match **Language** (`rus`, `eng`, `jpn`, etc.), **Codec** (`hevc`, `aac`, `ac3`, `ass`, `subrip`, etc.), and **Title**.
- Selecting rules automatically narrows visible tracks and checks matching streams across the entire multi-file queue (e.g. picking only English audio + English subtitles across a full season in one click).
- The reset button above the stream switches clears active filter rules without removing queued files.

---

## 3. "Settings" Tab (Packaging & Output Layout)

### Stream Packaging

- **Pack streams *(enabled)*** — wraps demuxed streams into standard playback/NLE-ready containers (`MP4` for video, `M4A` for audio, `MKS` for subtitles) preserving timestamps cleanly.
- **Raw streams *(disabled)*** — writes untouched elementary bitstreams (`RAW`: `.h264`, `.hevc`, `.aac`, `.ac3`, `.flac`), native subtitle streams, and attached fonts/images without container wrapping.

### Folders & Name Safety

- **Create subfolders** — creates a dedicated folder named after each source file so extracted streams and font files from batch queues never collide.
- **Save alongside original** — outputs streams (or per-file subfolders) inside each source file's folder instead of the shared directory bar at the bottom.
- Existing files on disk are never overwritten; conflicting filenames automatically receive a free numeric suffix.
