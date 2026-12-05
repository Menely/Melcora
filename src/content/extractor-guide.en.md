# Extractor Reference Guide

> The Extractor inspects media containers (`MKV`, `MP4`, `MOV`, `WebM`, `TS`, etc.) using `ffprobe` and demuxes selected video, audio, subtitle, and font attachment streams without re-encoding (`FFmpeg`).

---

## Workflow Overview

| Step | Action |
|---|---|
| 1 | Add media files or folders — streams are scanned automatically |
| 2 | Select individual tracks in **Tree** or apply rules under **Tracks** |
| 3 | Choose raw demuxing vs container wrapping under **Settings** |
| 4 | Pick an output directory (or **Save alongside original**) and run extraction |

---

## 1. Stream Tree & Queue

### Stream Tree

- Lists every container and its internal streams (video, audio, subtitles, attachments/fonts) with language, codec, bitrate, and metadata.
- Supports quick single-track extraction, isolate-track selection, and batch collapse/expand.

### Files View & Plan Card

- **Files** view displays the compact container queue with selected/total track counts per file.
- **Extraction Plan** summarizes selected stream counts by type and shows target extensions (`RAW` vs `MP4`/`M4A`/`MKS`).

---

## 2. Track Filters & Rules

### Stream Kind Toggles

- Enable or hide **Video**, **Audio**, **Subtitles**, and **Fonts/Attachments** globally across the tree.

### Language & Codec Rules

- Filter visible tracks by language (`rus`, `eng`, `jpn`, etc.) or codec to batch-select matching streams across large multi-file queues.

---

## 3. Packaging & Output Options

### Stream Packaging

- **Pack into containers** *(enabled)* — wraps extracted streams into playback/NLE-ready containers (`MP4` for video, `M4A` for audio, `MKS` for subtitles).
- **Raw streams** *(disabled)* — extracts elementary bitstreams (`RAW`), native subtitle containers, and font files (`.ttf`/`.otf`).

### Output Folder Layout

- **Create subfolder per file** — isolates extracted streams inside a folder named after each source file.
- **Save alongside original** — writes outputs (or per-file subfolders) in each source file's parent directory.
- Name collisions never overwrite existing files; unique suffixes are assigned automatically.
