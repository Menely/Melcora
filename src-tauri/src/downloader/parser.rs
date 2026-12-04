//! Чистые функции разбора вывода, аргументов и JSON-метаданных `yt-dlp`.

use crate::ffmpeg::parser::{json_f64, json_i64, json_str};
use crate::{DownloadProgress, MelcoraError, Result, SubtitleFormat, VideoFormat, VideoMetadata};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

const ALLOWED_AUDIO_FORMATS: &[&str] = &[
    "mp3", "m4a", "opus", "flac", "wav", "vorbis", "aac", "alac", "wma",
];

static FULL_PROGRESS_REGEX: OnceLock<Option<Regex>> = OnceLock::new();
static PERCENT_ONLY_REGEX: OnceLock<Option<Regex>> = OnceLock::new();
static SPEED_REGEX: OnceLock<Option<Regex>> = OnceLock::new();
static ETA_REGEX: OnceLock<Option<Regex>> = OnceLock::new();
static SIZE_REGEX: OnceLock<Option<Regex>> = OnceLock::new();

/// Проверяет, что формат аудио входит в белый список форматов, поддерживаемых `yt-dlp`.
#[must_use]
pub fn is_valid_audio_format(format: Option<&str>) -> bool {
    let Some(raw) = format.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    ALLOWED_AUDIO_FORMATS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(raw))
}

/// Разбивает строку дополнительных флагов на отдельные аргументы с учётом кавычек и экранирования.
#[must_use]
pub fn split_arguments(input: Option<&str>) -> Vec<String> {
    let Some(raw) = input.filter(|s| !s.trim().is_empty()) else {
        return Vec::new();
    };

    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote_char: Option<char> = None;
    let mut has_content = false;
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\\'
            && quote_char != Some('\'')
            && let Some(&next_ch) = chars.peek()
            && (next_ch == '"' || next_ch == '\'' || next_ch == '\\')
        {
            current.push(next_ch);
            chars.next();
            has_content = true;
            continue;
        }

        if let Some(q) = quote_char {
            if ch == q {
                quote_char = None;
                has_content = true;
                continue;
            }
            current.push(ch);
            has_content = true;
            continue;
        }

        if ch == '"' || ch == '\'' {
            quote_char = Some(ch);
            has_content = true;
            continue;
        }

        if ch.is_whitespace() {
            if has_content {
                args.push(std::mem::take(&mut current));
                has_content = false;
            }
            continue;
        }

        current.push(ch);
        has_content = true;
    }

    if has_content {
        args.push(current);
    }

    args
}

/// Отделяет содержательные строки ошибок `yt-dlp` от служебных строк прогресса и отладки.
#[must_use]
pub fn extract_meaningful_error(standard_error: &str) -> String {
    if standard_error.trim().is_empty() {
        return "yt-dlp не вернул описание ошибки.".to_owned();
    }

    let lines: Vec<&str> = standard_error
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with("[download]")
                && !line.starts_with("[debug]")
                && !line.starts_with("[info]")
        })
        .rev()
        .take(15)
        .collect();

    if lines.is_empty() {
        standard_error.to_owned()
    } else {
        lines.join("\n")
    }
}

/// Пытается разобрать строку вывода `yt-dlp` в структуру [`DownloadProgress`].
#[must_use]
pub fn try_parse_progress(line: &str) -> Option<DownloadProgress> {
    if line.trim().is_empty() {
        return None;
    }

    let full_re = FULL_PROGRESS_REGEX
        .get_or_init(|| {
            Regex::new(
                r"\[download\]\s+(?P<percent>[\d.]+)%\s+of\s+(?P<size>[~]?\s*[\d.]+[a-zA-Z]+)\s+at\s+(?P<speed>[\d.]+\w+/s).*?ETA\s+(?P<eta>[\d:]+)",
            )
            .ok()
        })
        .as_ref()?;

    if let Some(caps) = full_re.captures(line) {
        let percent = caps
            .name("percent")
            .and_then(|m| m.as_str().parse::<f64>().ok())
            .unwrap_or(0.0);
        return Some(DownloadProgress {
            percent,
            speed: caps
                .name("speed")
                .map(|m| m.as_str().to_owned())
                .unwrap_or_default(),
            eta: caps
                .name("eta")
                .map_or_else(|| "--".to_owned(), |m| m.as_str().to_owned()),
            total_size: caps
                .name("size")
                .map(|m| m.as_str().to_owned())
                .unwrap_or_default(),
            status_line: line.trim().to_owned(),
        });
    }

    let percent_re = PERCENT_ONLY_REGEX
        .get_or_init(|| Regex::new(r"\[download\]\s+(?P<percent>[\d.]+)%").ok())
        .as_ref()?;
    let pct_caps = percent_re.captures(line)?;
    let partial_percent = pct_caps
        .name("percent")
        .and_then(|m| m.as_str().parse::<f64>().ok())
        .unwrap_or(0.0);

    let speed_re = SPEED_REGEX
        .get_or_init(|| Regex::new(r"at\s+(?P<speed>[\d.]+\S+/s)").ok())
        .as_ref();
    let eta_re = ETA_REGEX
        .get_or_init(|| Regex::new(r"ETA\s+(?P<eta>[\d:]+)").ok())
        .as_ref();
    let size_re = SIZE_REGEX
        .get_or_init(|| Regex::new(r"of\s+(?P<size>[~]?\s*[\d.]+[a-zA-Z]+)").ok())
        .as_ref();

    Some(DownloadProgress {
        percent: partial_percent,
        speed: speed_re
            .and_then(|re| re.captures(line))
            .and_then(|c| c.name("speed"))
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default(),
        eta: eta_re
            .and_then(|re| re.captures(line))
            .and_then(|c| c.name("eta"))
            .map_or_else(|| "--".to_owned(), |m| m.as_str().to_owned()),
        total_size: size_re
            .and_then(|re| re.captures(line))
            .and_then(|c| c.name("size"))
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default(),
        status_line: line.trim().to_owned(),
    })
}

/// Разбирает JSON/JSONL-вывод `yt-dlp --dump-json` в доменную модель [`VideoMetadata`].
pub fn parse_metadata(standard_output: &str) -> Result<VideoMetadata> {
    let trimmed = standard_output.trim();
    if trimmed.is_empty() {
        return Err(MelcoraError::ParseError {
            context: "yt-dlp".to_owned(),
            message: "Пустой вывод метаданных от yt-dlp.".to_owned(),
        });
    }

    let first_line = trimmed
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(trimmed);

    let json_slice = if first_line.starts_with('{') && first_line.ends_with('}') {
        first_line
    } else {
        trimmed
    };

    let root: Value = serde_json::from_str(json_slice).map_err(|err| MelcoraError::ParseError {
        context: "yt-dlp".to_owned(),
        message: format!("Ошибка разбора JSON от yt-dlp: {err}"),
    })?;

    let mut formats = Vec::new();
    if let Some(items) = root.get("formats").and_then(Value::as_array) {
        for item in items {
            push_format(&mut formats, item);
        }
    }

    let mut subtitles = Vec::new();
    read_subtitle_group(&root, "subtitles", false, &mut subtitles);
    read_subtitle_group(&root, "automatic_captions", true, &mut subtitles);

    let view_count = root
        .get("view_count")
        .map_or_else(|| "0".to_owned(), Value::to_string);

    Ok(VideoMetadata {
        id: json_str(&root, "id").to_owned(),
        title: non_empty_str(&root, "title", "Unknown"),
        channel: non_empty_str(&root, "uploader", "Unknown"),
        view_count,
        duration: format_duration(&root),
        thumbnail_url: json_str(&root, "thumbnail").to_owned(),
        formats,
        subtitles,
    })
}

/// Форматирует размер в мегабайтах по двоичной шкале (`1024 * 1024`).
#[must_use]
pub fn format_megabytes(bytes: i64) -> String {
    let mb = (bytes as f64) / 1024.0 / 1024.0;
    format!("{mb:.2} MB")
}

fn push_format(formats: &mut Vec<VideoFormat>, format: &Value) {
    let vcodec = non_empty_str(format, "vcodec", "none");
    let acodec = non_empty_str(format, "acodec", "none");
    let ext = json_str(format, "ext").to_owned();

    let base = VideoFormat {
        format_id: json_str(format, "format_id").to_owned(),
        extension: ext.clone(),
        resolution: read_resolution(format),
        file_size: read_file_size(format),
        video_codec: vcodec.clone(),
        audio_codec: acodec.clone(),
        fps: read_fps(format),
        note: json_str(format, "format_note").to_owned(),
        audio_status: if acodec == "none" {
            "Will merge audio".to_owned()
        } else {
            "Built-in audio".to_owned()
        },
        hdr: read_dynamic_range(format),
        bitrate: read_bitrate(format),
        language: json_str(format, "language").to_owned(),
    };

    let requires_webm = vcodec != "none"
        && (contains_ascii_ci(&vcodec, b"av01") || contains_ascii_ci(&vcodec, b"vp9"))
        && !ext.eq_ignore_ascii_case("webm");

    if requires_webm {
        let mut webm_variant = base.clone();
        webm_variant.extension = "webm".to_owned();
        formats.push(base);
        formats.push(webm_variant);
    } else {
        formats.push(base);
    }
}

fn read_subtitle_group(
    root: &Value,
    group_name: &str,
    is_auto_generated: bool,
    out: &mut Vec<SubtitleFormat>,
) {
    let Some(group) = root.get(group_name).and_then(Value::as_object) else {
        return;
    };

    for (lang_code, entries) in group {
        let Some(items) = entries.as_array() else {
            continue;
        };

        for item in items {
            out.push(SubtitleFormat {
                language_code: lang_code.clone(),
                name: non_empty_str(item, "name", lang_code),
                ext: non_empty_str(item, "ext", "vtt"),
                is_auto_generated,
            });
        }
    }
}

fn non_empty_str(obj: &Value, key: &str, default_val: &str) -> String {
    match obj.get(key).and_then(Value::as_str) {
        Some(s) if !s.is_empty() => s.to_owned(),
        _ => default_val.to_owned(),
    }
}

fn format_duration(root: &Value) -> String {
    let Some(seconds) = json_f64(root, "duration").filter(|s| s.is_finite() && *s >= 0.0) else {
        return "Unknown".to_owned();
    };

    let total = seconds.round() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

fn read_resolution(format: &Value) -> String {
    let w = json_i64(format, "width").unwrap_or(0);
    let h = json_i64(format, "height").unwrap_or(0);
    if w > 0 && h > 0 {
        format!("{w}x{h}")
    } else {
        "audio only".to_owned()
    }
}

fn read_fps(format: &Value) -> String {
    match json_f64(format, "fps") {
        Some(fps) if fps > 0.0 => format!("{fps}fps"),
        _ => String::new(),
    }
}

fn read_file_size(format: &Value) -> String {
    if let Some(exact) = json_i64(format, "filesize").filter(|v| *v > 0) {
        return format_megabytes(exact);
    }
    if let Some(approx) = json_i64(format, "filesize_approx").filter(|v| *v > 0) {
        return format!("~{}", format_megabytes(approx));
    }
    "Unknown".to_owned()
}

fn read_dynamic_range(format: &Value) -> String {
    let range = non_empty_str(format, "dynamic_range", "SDR");
    if contains_ascii_ci(&range, b"HDR") {
        "HDR".to_owned()
    } else {
        "SDR".to_owned()
    }
}

fn read_bitrate(format: &Value) -> String {
    for key in ["tbr", "vbr", "abr"] {
        if let Some(br) = json_f64(format, key) {
            return format!("~{br:.0} kbps");
        }
    }
    String::new()
}

fn contains_ascii_ci(haystack: &str, needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}
