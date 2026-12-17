# Downloader Reference Guide

> The Downloader fetches video, audio streams, and subtitles from supported sites using `yt-dlp`, with granular stream selection tables, browser cookies, credential presets, and optional MKV subtitle muxing.

---

## Quick Start

| Step | Action |
|---|---|
| 1 | Paste a media URL into the bottom field (or click the Paste button) and press **Analyze** (or `Enter`). |
| 2 | In the **Formats** tab, pick the desired video quality, audio track, and (optionally) subtitle language. |
| 3 | Choose a destination folder and select a mode on the right: **Video**, **Audio only**, or **Video + Subs**. |
| 4 | Click **Download**. You can stop either URL analysis or an active download at any time via **Cancel**. |

---

## 1. Download Modes & Format Tables

- **Video** — combines the chosen video stream and audio stream (remuxing automatically via `FFmpeg` when needed).
- **Audio only** — downloads the audio stream and extracts it into the chosen target codec (`MP3`, `M4A`, `FLAC`).
- **Video + Subs** — downloads video, audio, and the selected subtitle track; enabling **Pack into MKV** muxes subtitles cleanly into the `.mkv` container.

### Stream Table Tips

- Use the **Format** dropdown inside each row to switch between container or HDR variants (`MP4`, `WEBM`, `HDR`, etc.).
- Clicking any row activates that stream group immediately with its best recommended variant preselected.

---

## 2. Authorization, Cookies & Metadata

- **Authorization** — supplies credentials from a saved account preset via an isolated temporary `.netrc` file that is cleaned up automatically after the run.
- **Use Cookies** — reads session cookies from the chosen browser for age-gated or subscription content:
  - **Windows** and **Linux**: `Chrome`, `Edge`, `Firefox`, `Opera`, `Vivaldi`, `Brave`.
  - **macOS**: also supports `Safari`.
- **Embed metadata & cover** — writes title, uploader tags, and thumbnail art into the final media file.
- All required binaries (`yt-dlp`, `deno`, `ffmpeg`) run portably from the application's `tools/` directory.
