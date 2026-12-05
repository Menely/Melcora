# Transcoder Reference Guide

> The Transcoder re-encodes video files with granular control over hardware acceleration, rate control, HandBrake-inspired cleanup filters, audio/subtitle streams, and safe atomic output.

---

## Quick Presets by Scenario

| Scenario | Recommended Setup |
|---|---|
| Best compression & quality | `Processor (CPU)` + `H.265 / HEVC` or `AV1`, `CRF` mode, `slow` / `medium` preset |
| Fastest GPU encoding | `NVIDIA (NVENC)` / `AMD (AMF)` / `Intel (QSV)` / `VA-API` / `VideoToolbox`, `CRF` mode |
| Mathematical lossless (`Lossless`) | `Lossless` rate control (`CPU`: `H.264`/`HEVC`/`VP9`; `NVENC`: `H.264`/`HEVC`/`AV1`) |
| Predictable file size | `Bitrate` rate control + target `kbps` (e.g. `4000`–`8000`) |
| Keep each source extension | `Original` container (each video keeps `.mkv`, `.mp4`, `.mov`, etc.) |
| Lossless stream archiving | `MKV` container, Audio `Copy`, Subtitles `Copy` |

---

## 1. "Video" Tab

### "Format & Quality" Card

- **Encoder**:
  - `Processor (CPU)` — software encoders (`libx264`, `libx265`, `libsvtav1`, `libvpx-vp9`), highest compression efficiency per bit.
  - `NVIDIA (NVENC)` — hardware encoding on NVIDIA GPUs (Windows & Linux).
  - `AMD (AMF)` — hardware encoding on AMD Radeon GPUs (Windows).
  - `Intel (Quick Sync)` — Intel iGPU / Arc hardware encoding (Windows & Linux).
  - `Linux (VA-API)` — Linux hardware encoding via `/dev/dri/renderD128` (Intel / AMD).
  - `Apple (VideoToolbox)` — macOS hardware encoding (`H.264`, `HEVC`).
- **Video codec**:
  - `H.264` — widest compatibility with TVs, browsers, and legacy hardware.
  - `H.265 / HEVC` — roughly 25–40% smaller than H.264 at similar quality, supports `10-bit`.
  - `AV1` — modern royalty-free codec with high compression density (`MKV`, `MP4`, `WebM`).
  - `VP9` — open codec suited for `MKV` and `WebM`.
- **Rate control**:
  - `CRF` — constant visual quality (`0` nearly lossless, `18`–`24` balanced for H.264/HEVC, `26`–`34` typical for AV1/VP9). On hardware encoders, automatically maps to `CQ` / `CQP` / `Global Quality` / `QP`.
  - `Bitrate` — target video bitrate in `kbps` (`200`–`100000`) when file size matters most.
  - `Lossless` — mathematically lossless encoding (`CPU` `H.264`/`HEVC`/`VP9`, plus `NVIDIA NVENC`). Produces much larger files and automatically bypasses restrictive `H.264` encoder profiles.
- **Speed preset** — trades encoding time for compression efficiency:
  - `CPU`: `ultrafast` through `veryslow` (`medium` / `slow` recommended); `AV1` uses `0`–`13` (default `6`), `VP9` uses `0`–`5` (default `2`).
  - `NVENC`: `p1` (fastest) through `p7` (best quality), default `p4`.
  - `AMF`, `VA-API`, `VideoToolbox`: `Speed`, `Balanced`, `Quality`.

### "Frame & Profile" Card

- **Container**:
  - `Original` — preserves each input's container (rare formats fall back safely to `MKV`).
  - `MKV` — flexible container supporting all codecs, stream copying, and font attachments.
  - `MP4` — broad playback compatibility; audio uses `AAC`, text subtitles use `mov_text`, and `+faststart` is enabled.
  - `WebM` — web-focused container for `VP9`/`AV1` and `Opus` audio.
- **Resolution** — downscale ceiling (`Original`, `2160p`, `1440p`, `1080p`, `720p`, `480p`); sources smaller than the ceiling are never upscaled.
- **Frame rate** — target FPS (`Original`, `60`, `30`, `24`).
- **Frame rate mode** *(HandBrake style)*:
  - `Variable (VFR)` — preserves source variable timing (fewer duplicate frames).
  - `Constant (CFR)` — enforces constant frame cadence (`-fps_mode cfr`), preventing audio drift in video editors.
- **Bit depth**:
  - `Auto` — matches source depth (or selects `10-bit` automatically when `Main10` profile is active).
  - `8-bit (yuv420p)` — universal compatibility across hardware H.264 and older players.
  - `10-bit (yuv420p10le)` — reduces gradient banding in `HEVC`, `AV1`, and `VP9` (mapped to `p010le` / `p010` on GPU).
- **Encoder profile**:
  - `H.264`: `Baseline`, `Main`, `High` (`Baseline` automatically maps to `constrained_baseline` on `AMF` / `VA-API`).
  - `HEVC`: `Main` (8-bit) or `Main10` (10-bit).
- **Encoder tune** *(CPU H.264 / HEVC)* — optimizes encoding for `Film`, `Animation`, `Grain`, or `Fast decode`.

---

## 2. "Filters" Tab

Filters run in proper spatial/temporal order and remain cross-platform across all operating systems.

### "Cleanup & Sharpness" Card

- **Deinterlace** — removes combing artifacts from interlaced broadcasts/camcorders before scaling:
  - `Yadif (Fast)` — fast spatial/temporal deinterlacing.
  - `Bwdif (Bob)` — higher-detail motion-adaptive deinterlacing.
- **Deblock** — reduces macroblock artifacts on heavily compressed sources (`Weak`, `Strong`).
- **Denoise (`hqdn3d`)** — smooths sensor noise/grain so encoders allocate bits cleanly (`Light`, `Medium`, `Strong`).
- **Sharpen (`unsharp`)** — subtle post-scale edge clarity enhancement (`Light`, `Medium`).
- **Remove black bars** — runs a HandBrake-style duration-adaptive `cropdetect` pre-scan (`limit=24`, even 2 px bounding union across up to 5 evenly spaced points so dark intros don't clip real content). Automatically crops `letterbox` / `pillarbox` borders prior to scaling, and skips cropping when no borders exist.

### "Color & Tone" Card

- **Grayscale output** — removes color saturation (`hue=s=0`) while preserving pixel format compatibility with hardware encoders (`NVENC`, `AMF`, `QSV`, `VA-API`).

---

## 3. "Streams" Tab

### "Audio" Card

- **Audio tracks**:
  - `Copy` — keeps original audio bitstreams untouched (`MKV` / compatible `Original` containers).
  - `AAC (FFmpeg)` — broad compatibility (`MP4`, `MKV`).
  - `Opus` — transparent quality at low bitrates (`MKV`, `WebM`).
  - `Remove` — strips all audio streams (`-an`).
- **Bitrate & Channels** *(when re-encoding)* — `96`–`320 kbps`; `Original`, `Stereo (2.0)`, or `Mono (1.0)`.
- **Loudness (`loudnorm`)** — levels perceived volume when re-encoding to `AAC` or `Opus`: `EBU R128 Ref (-23 LUFS)`, `Balanced (-16 LUFS)`, or `Web / YouTube (-14 LUFS)`.

### "Subtitles" Card

- **Subtitles**:
  - `Copy` — preserves subtitle streams and attached fonts (`MKV`).
  - `Convert to text` — transcodes text subtitles for the target container (`mov_text` in `MP4`, `webvtt` in `WebM`, `srt` in `MKV`).
  - `Remove` — strips subtitles (`-sn`).

---

## 4. "Output" Tab

- **Save alongside original** — writes outputs into each source file's folder and disables the global directory field.
- **Filename suffix** — appended before the extension (e.g., `clip_transcoded.mkv`).
- **Allow replacing existing results** — when disabled, existing files are never overwritten; a free numeric suffix is chosen instead. Source files are never overwritten.
- **Preserve metadata and chapters** — copies tags, stream languages, and chapter markers (`-map_metadata 0`, `-map_chapters 0`).
- **Concurrent jobs** — number of files encoded simultaneously (`1`–`4`). With hardware encoders, `1`–`2` is recommended to avoid VRAM contention.
