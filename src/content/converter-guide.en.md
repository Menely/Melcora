# Converter Reference Guide

> The Converter batch-processes videos, audio, documents, and images by routing each category automatically to the appropriate tool (`FFmpeg`, `QAAC`, `ImageMagick`, `LibreOffice`). For granular bitrate/filter control on videos, use **Transcoder**.

---

## Quick Format Guide

| Category | Scenario | Recommendation |
|---|---|---|
| Video | Universal archive with all streams | `MKV`, Audio `Copy stream`, Subtitles `Copy` |
| Video | Phones, TVs, editing & browsers | `MP4`, Audio `Re-encode` (`AAC`), Subtitles `Convert` (`MOV_TEXT`) |
| Video | Compact web delivery | `WebM` (`VP9` + `Opus`, `WebVTT` subtitles) |
| Audio | Bit-exact lossless archive | `FLAC` (level `8`, lossless) or `WAV (24-bit)` / `ALAC` |
| Audio | Small file with transparent quality | `AAC` (`QAAC VBR 127` on Windows or `FFmpeg 256 kbps`) or `OPUS 192 kbps` |
| Documents | Print/view-ready document | `PDF` via `LibreOffice` |
| Images | Screenshots & graphics without loss | `PNG` (`Standard (6)` or `Maximum (9)` — **lossless at every level**) or lossless `WEBP` |
| Images | Compact photos | `WEBP` or `AVIF` at `80%`–`90%` quality (or `JPG 90%`) |

---

## 1. "Video" Tab

- **Format**:
  - `MKV` — most flexible container; supports copying nearly any audio/subtitle codec and attachments.
  - `MP4`, `MOV`, `M4V` — wide compatibility; text subtitles use `MOV_TEXT`.
  - `WebM` — encodes video to `VP9` and audio to `Opus`.
  - `AVI`, `TS` — legacy compatibility containers.
- **Audio Track**: `Copy stream` (lossless passthrough), `Re-encode` (`AAC`, `OPUS`, `MP3`, `AC3`, `EAC3`, `FLAC`), or `Remove audio` (`-an`).
- **Subtitles**: `Copy`, `Convert` (`SRT`, `ASS`, `WebVTT`, `MOV_TEXT`), or `Remove`.

---

## 2. "Audio" Tab

- **Lossless Formats**: `WAV`, `FLAC`, `ALAC`.
- **Lossy Formats**: `AAC`, `OPUS`, `MP3`, `AC3`, `EAC3`.
- **AAC Encoder** *(Windows)*: `QAAC` (Apple CoreAudio TVBR presets: `VBR 109`, `VBR 112`, `VBR 127`) or built-in `FFmpeg` (`128`–`320 kbps`, used automatically on Linux and macOS).
- **WAV Bit Depth**: `16-bit` (CD standard), `24-bit` (studio headroom), `32-bit Float` (for DAW mastering).
- **FLAC Compression (`4`, `6`, `8`, `10`, `12`)**: **Always 100% lossless.** Higher numbers spend more CPU time to produce smaller files without affecting sound quality.
- **Bitrate**: `128`–`320 kbps` for stereo codecs and `192`–`448 kbps` for multichannel `AC3` / `EAC3`.

---

## 3. "Documents" Tab

- **Format**: `PDF`, `DOCX`, `DOC` via `LibreOffice` (`soffice`) using isolated temporary user profiles under `temp/`.

---

## 4. "Images" Tab

- **Format**:
  - `PNG` — **lossless** raster format with alpha transparency (ideal for UI, screenshots, diagrams).
  - `JPG` / `JPEG` — lossy compression suited for photographs.
  - `WEBP` — modern format supporting both lossy compression and **Lossless** mode with transparency.
  - `AVIF` / `HEIC` — high-efficiency modern image codecs with superior compression density.
  - `BMP` — uncompressed raw bitmap.
- **PNG Compression Level (`Fast (3)`, `Standard (6)`, `Maximum (9)`)**:
  - **Important: PNG is 100% lossless at every compression level — visual quality never degrades!**
  - Numbers `3`, `6`, and `9` control zlib deflate effort only:
    - `Fast (3)` — fastest encoding, slightly larger file size, identical pixel output.
    - `Standard (6)` — balanced speed and size.
    - `Maximum (9)` — **smallest file size** with **identical 100% lossless quality**, at the cost of extra CPU time.
- **Photo Quality (`100%`, `90%`, `80%`, `70%`, `50%`)**:
  - Applies only to lossy formats (`JPG`, `JPEG`, `AVIF`, `HEIC`, and lossy `WEBP`). Higher percentage = better image detail and larger files.
- **WEBP Lossless** — enables bit-exact lossless WebP encoding (hiding the lossy `%` selector).

---

## 5. General Settings & Queue Plan

- **Queue Plan Card** — summarizes queued file counts by category, target formats, and resolved output directories. Click a row to jump to its settings tab or remove an entire category.
- **Save alongside original** — writes outputs next to each input file instead of the shared output directory; individual files or categories can also override output folders via the queue context menu.
- **Concurrency** — configure parallel workers per category or with a shared override (`Auto` or `1`–`8`).
- **Filename Suffix** — appended before the extension (default `_conv`). Existing files and originals are never overwritten; conflicts automatically receive a unique index.
