//! Форматирование подписей файлов, дорожек и иконок для инструмента «Экстрактор».

use crate::MediaStreamInfo;
use std::fs;
use std::path::Path;

const AUDIO_GLYPH: &str = "\u{E8D6}";
const FILE_GLYPH: &str = "\u{E714}";

/// Формирует подпись файла с размером (`"video.mkv (1.24 ГБ)"`).
#[must_use]
pub fn build_file_caption(path: &Path) -> String {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string_lossy().into_owned());

    match fs::metadata(path) {
        Ok(meta) => format!("{file_name} ({})", format_file_size(meta.len())),
        Err(_) => file_name,
    }
}

/// Возвращает глиф иконки файла по его расширению.
#[must_use]
pub fn resolve_file_glyph(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase());

    match ext.as_deref() {
        Some("mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg") => AUDIO_GLYPH,
        _ => FILE_GLYPH,
    }
}

/// Возвращает глиф иконки по типу потока.
#[must_use]
pub fn get_track_icon_glyph(track_type: &str) -> &'static str {
    match track_type {
        "video" => "\u{E714}",
        "audio" => "\u{E7F6}",
        "subtitle" => "\u{E8D2}",
        "attachment" => "\u{E723}",
        _ => "\u{E8A5}",
    }
}

/// Форматирует человекочитаемую метку потока (`Видео #0 • H264 • 1920x1080 • "Title"`).
#[must_use]
pub fn format_track_label(stream: &MediaStreamInfo) -> String {
    let mut parts = Vec::new();
    let type_name = match stream.stream_type.as_str() {
        "video" => "Видео",
        "audio" => "Аудио",
        "subtitle" => "Субтитры",
        "attachment" => "Шрифт",
        _ => "Поток",
    };
    parts.push(format!("{type_name} #{}", stream.index));

    if stream.stream_type == "attachment" {
        if !stream.filename.is_empty() {
            parts.push(stream.filename.clone());
        } else if !stream.codec.is_empty() {
            parts.push(stream.codec.to_uppercase());
        }
    } else if !stream.codec.is_empty() {
        parts.push(stream.codec.to_uppercase());
    }

    if !stream.language.is_empty()
        && stream.stream_type != "video"
        && stream.stream_type != "attachment"
    {
        parts.push(stream.language.to_uppercase());
    }

    if stream.stream_type == "video" && stream.width > 0 && stream.height > 0 {
        parts.push(format!("{}x{}", stream.width, stream.height));
    }

    if stream.stream_type == "audio" && stream.channels > 0 {
        parts.push(format!("{} ch", stream.channels));
    }

    if !stream.title.is_empty() {
        parts.push(format!("\"{}\"", stream.title));
    }

    parts.join(" • ")
}

/// Нормализует код языка потока для правил фильтрации (`und`/пусто -> `"UND"`).
#[must_use]
pub fn normalize_language(language: &str) -> String {
    let trimmed = language.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("und") {
        "UND".to_string()
    } else {
        trimmed.to_uppercase()
    }
}

/// Форматирует размер файла в байтах в человекочитаемый вид (`Б`, `КБ`, `МБ`, `ГБ`, `ТБ`).
#[must_use]
pub fn format_file_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["Б", "КБ", "МБ", "ГБ", "ТБ"];
    let mut len = bytes as f64;
    let mut order = 0usize;

    while len >= 1024.0 && order < UNITS.len() - 1 {
        order += 1;
        len /= 1024.0;
    }

    let formatted = format!("{len:.2}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed} {}", UNITS[order])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_track_label_shows_attachment_filename_even_without_codec() {
        let stream = MediaStreamInfo {
            index: 12,
            stream_type: "attachment".to_owned(),
            codec: String::new(),
            filename: "Roboto-Medium.ttf".to_owned(),
            ..MediaStreamInfo::default()
        };
        assert_eq!(format_track_label(&stream), "Шрифт #12 • Roboto-Medium.ttf");
    }
}
