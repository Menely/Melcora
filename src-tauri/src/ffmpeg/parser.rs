//! Чистые функции разбора вывода `ffmpeg`/`ffprobe` и подбора расширений потоков.

use crate::MediaStreamInfo;
use serde_json::Value;
use std::time::Duration;

/// Краткое описание потока контейнера для построения аргументов извлечения.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamDescriptor {
    /// Абсолютный индекс потока в контейнере.
    pub index: i32,
    /// Внутренний тип потока ffmpeg: `"v"`, `"a"`, `"s"`, `"t"`.
    pub kind: &'static str,
    /// Имя кодека в нижнем регистре.
    pub codec: String,
}

/// Разбирает процент выполнения из строки вывода `ffmpeg` вида `time=HH:MM:SS.ff`.
#[must_use]
pub fn parse_progress(line: &str, total_duration: Duration) -> Option<f64> {
    if line.is_empty() || total_duration.is_zero() {
        return None;
    }

    let time_idx = line.find("time=")?;
    let rest = &line[time_idx + 5..];
    let token = rest.split(|c: char| c.is_whitespace()).next().unwrap_or("");

    let current_secs = parse_ffmpeg_timestamp(token)?;
    let percent = (current_secs / total_duration.as_secs_f64()) * 100.0;
    Some(percent.clamp(0.0, 100.0))
}

fn parse_ffmpeg_timestamp(value: &str) -> Option<f64> {
    let mut parts = value.split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || hours < 0.0 || minutes < 0.0 || seconds < 0.0 {
        return None;
    }
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

/// Выделяет содержательную часть ошибки `ffmpeg`, отбрасывая строки прогресса и подсказку `Press [q]`.
#[must_use]
pub fn extract_meaningful_error(standard_error: &str) -> String {
    if standard_error.trim().is_empty() {
        return "Подробности отсутствуют.".to_owned();
    }

    let mut meaningful: Vec<&str> = standard_error
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty() && !l.contains("frame=") && !l.starts_with("Press [q]"))
        .rev()
        .take(12)
        .collect();
    meaningful.reverse();

    if meaningful.is_empty() {
        standard_error.to_owned()
    } else {
        meaningful.join("\n")
    }
}

/// Разбирает CSV-вывод `ffprobe -show_entries stream=index,codec_name,codec_type -of csv=p=0`.
#[must_use]
pub fn parse_streams_csv(csv_output: &str) -> Vec<StreamDescriptor> {
    let mut streams = Vec::new();

    for line in csv_output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let mut parts = trimmed.split(',');
        let Some(index) = parts.next().and_then(|s| s.trim().parse::<i32>().ok()) else {
            continue;
        };
        let Some(codec_raw) = parts.next() else {
            continue;
        };
        let Some(type_raw) = parts.next() else {
            continue;
        };

        if let Some(kind) = map_codec_type_to_kind(type_raw.trim()) {
            streams.push(StreamDescriptor {
                index,
                kind,
                codec: codec_raw.trim().to_ascii_lowercase(),
            });
        }
    }

    streams
}

/// Преобразует предварительно прочитанные [`MediaStreamInfo`] во внутренние дескрипторы.
#[must_use]
pub fn from_media_stream_infos(known: &[MediaStreamInfo]) -> Vec<StreamDescriptor> {
    known
        .iter()
        .filter_map(|info| {
            let kind = map_codec_type_to_kind(&info.stream_type)?;
            (info.index >= 0).then(|| StreamDescriptor {
                index: info.index,
                kind,
                codec: info.codec.trim().to_ascii_lowercase(),
            })
        })
        .collect()
}

/// Разбирает JSON-вывод `ffprobe -print_format json -show_streams`.
#[must_use]
pub fn parse_streams_json(json_output: &str) -> Vec<MediaStreamInfo> {
    let Ok(root) = serde_json::from_str::<Value>(json_output) else {
        return Vec::new();
    };

    let Some(streams) = root.get("streams").and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut result = Vec::with_capacity(streams.len());
    for stream in streams {
        let index = json_i64(stream, "index")
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(-1);
        if index < 0 {
            continue;
        }

        result.push(MediaStreamInfo {
            index,
            stream_type: json_str(stream, "codec_type").to_ascii_lowercase(),
            codec: json_str(stream, "codec_name").to_owned(),
            codec_long_name: json_str(stream, "codec_long_name").to_owned(),
            profile: json_str(stream, "profile").to_owned(),
            width: json_u32(stream, "width"),
            height: json_u32(stream, "height"),
            channels: json_u32(stream, "channels"),
            language: json_tag(stream, "language").to_owned(),
            filename: {
                let raw = json_tag(stream, "filename");
                if raw.is_empty() {
                    json_tag(stream, "name").to_owned()
                } else {
                    raw.to_owned()
                }
            },
            title: json_tag(stream, "title").to_owned(),
        });
    }

    result
}

/// Преобразует тип потока ffprobe во внутренний классификатор (`v`, `a`, `s`, `t`).
#[must_use]
pub fn map_codec_type_to_kind(codec_type: &str) -> Option<&'static str> {
    let trimmed = codec_type.trim();
    if trimmed.eq_ignore_ascii_case("video") || trimmed.eq_ignore_ascii_case("v") {
        Some("v")
    } else if trimmed.eq_ignore_ascii_case("audio") || trimmed.eq_ignore_ascii_case("a") {
        Some("a")
    } else if trimmed.eq_ignore_ascii_case("subtitle") || trimmed.eq_ignore_ascii_case("s") {
        Some("s")
    } else if trimmed.eq_ignore_ascii_case("attachment")
        || trimmed.eq_ignore_ascii_case("data")
        || trimmed.eq_ignore_ascii_case("t")
    {
        Some("t")
    } else {
        None
    }
}

/// Определяет расширение выходного файла для извлекаемого потока.
#[must_use]
pub fn resolve_extension(stream: &StreamDescriptor, pack_to_containers: bool) -> &'static str {
    match stream.kind {
        "v" => {
            if pack_to_containers {
                "mp4"
            } else {
                raw_video_extension(&stream.codec)
            }
        }
        "a" => audio_extension(&stream.codec, pack_to_containers),
        "s" => "mks",
        "t" if stream.codec.eq_ignore_ascii_case("otf") => "otf",
        "t" => "ttf",
        _ => "mkv",
    }
}

fn raw_video_extension(codec: &str) -> &'static str {
    if codec.eq_ignore_ascii_case("h264") || codec.eq_ignore_ascii_case("avc") {
        "h264"
    } else if codec.eq_ignore_ascii_case("mjpeg") {
        "mjpeg"
    } else if codec.eq_ignore_ascii_case("png") {
        "png"
    } else {
        "mkv"
    }
}

fn audio_extension(codec: &str, pack_to_containers: bool) -> &'static str {
    if codec.eq_ignore_ascii_case("aac") || codec.eq_ignore_ascii_case("alac") {
        return "m4a";
    }

    let direct = match codec.to_ascii_lowercase().as_str() {
        "flac" => Some("flac"),
        "mp3" => Some("mp3"),
        "opus" => Some("opus"),
        "vorbis" => Some("ogg"),
        "ac3" => Some("ac3"),
        "eac3" => Some("eac3"),
        "dts" => Some("dts"),
        "truehd" => Some("thd"),
        "pcm_s16le" | "pcm_s24le" | "pcm_s32le" | "pcm_f32le" => Some("wav"),
        _ => None,
    };

    if let Some(ext) = direct {
        return ext;
    }

    if pack_to_containers { "m4a" } else { "mka" }
}

pub(crate) fn json_str<'a>(val: &'a Value, key: &str) -> &'a str {
    val.get(key).and_then(Value::as_str).unwrap_or("")
}

pub(crate) fn json_tag<'a>(val: &'a Value, tag_name: &str) -> &'a str {
    let Some(tags) = val.get("tags").and_then(Value::as_object) else {
        return "";
    };
    if let Some(exact) = tags.get(tag_name).and_then(Value::as_str) {
        return exact;
    }
    tags.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(tag_name))
        .and_then(|(_, v)| v.as_str())
        .unwrap_or("")
}

pub(crate) fn json_i64(val: &Value, key: &str) -> Option<i64> {
    let raw = val.get(key)?;
    if let Some(num) = raw.as_i64() {
        Some(num)
    } else {
        raw.as_str().and_then(|s| s.parse::<i64>().ok())
    }
}

pub(crate) fn json_u32(val: &Value, key: &str) -> u32 {
    json_i64(val, key)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0)
}

pub(crate) fn json_f64(val: &Value, key: &str) -> Option<f64> {
    let raw = val.get(key)?;
    if let Some(num) = raw.as_f64() {
        Some(num)
    } else {
        raw.as_str().and_then(|s| s.parse::<f64>().ok())
    }
}
