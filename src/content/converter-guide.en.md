# Converter Reference Guide

> The Converter batch-processes video, audio, documents, and images by automatically routing each file category to the right tool (`FFmpeg`, `QAAC`, `ImageMagick`, `LibreOffice`).

---

## Quick Format Guide

| Category | Scenario | Recommendation |
|---|---|---|
| Video | Universal archive with all streams | `MKV`, Audio `Copy stream`, Subtitles `Copy stream` |
| Video | Phone, TV, and browser playback | `MP4`, Audio `AAC`, Subtitles `Convert` (`MOV_TEXT`) |
| Video | Compact web video | `WebM` (`VP9` + `Opus`) |
| Audio | Lossless archive | `FLAC` (compression `2`–`3`) or `WAV` / `ALAC` |
| Audio | High-compatibility lossy audio | `AAC` (`QAAC TVBR` on Windows or `FFmpeg 256k`) / `MP3` |
| Documents | Portable print/view document | `PDF` via `LibreOffice` |
| Images | Lossless compact web images | `WEBP` with `Lossless` enabled (or `90%` quality) |

---

## 1. Categories & Formats

### Video

- **Container** — `MKV`, `MP4`, `MOV`, `WebM`, `AVI`, `M4V`, `TS`.
- **Video Audio Mode**:
  - `Copy stream` — keeps original audio bitstreams untouched without quality loss.
  - `Re-encode` — transcodes audio to `AAC`, `OPUS`, `MP3`, `AC3`, `EAC3`, or `FLAC` using the configured audio bitrate.
  - `Remove audio` — strips audio tracks (`-an`).
- **Subtitles**: `Copy stream`, `Convert` (`SRT`, `ASS`, `WebVTT`, `MOV_TEXT`), or `Remove`.

### Audio

- **Format** — `AAC`, `WAV`, `FLAC`, `OPUS`, `MP3`, `ALAC`, `AC3`, `EAC3`.
- **AAC Encoder** *(Windows)* — `QAAC (Apple CoreAudio)` with `TVBR` quality presets, or `AAC (FFmpeg)` with explicit bitrate (`128`–`448 kbps`). Linux and macOS automatically use `FFmpeg`.
- **Bit Depth & Compression** — `WAV` depth (`16-bit`, `24-bit`, `32-bit Float`), `FLAC` compression level, and bitrate selector.

### Documents

- **Format** — `PDF`, `DOCX`, `DOC` executed via `soffice` in isolated temporary profiles under `temp/`.

### Images

- **Format** — `PNG`, `JPG`, `WEBP`, `AVIF`, `HEIC`, `BMP`, `JPEG`.
- **Quality & Compression** — `PNG` compression preset (`Fast 3`, `Standard 6`, `Max 9`), lossy quality (`50%`–`100%`), and `WEBP lossless`.

---

## 2. Queue Plan & Output Controls

### "Queue Plan" Card

- Displays per-category counts, target formats, and effective output folders.
- Clicking a category jumps straight to its settings tab; removing a category clears its queued items cleanly.

### Concurrency & Naming

- **Concurrency** — configurable per category or via a shared override (`Auto` or `1`–`8` parallel workers).
- **Filename Suffix** — optionally appended before the extension (e.g., `_conv`); source files are never overwritten.
- **Save alongside original** — writes outputs next to each source file instead of the shared output directory.
