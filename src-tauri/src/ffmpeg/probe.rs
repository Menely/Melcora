//! Глубокий анализ структуры медиафайла средствами `ffprobe`.

use crate::ffmpeg::parser::{json_f64, json_i64, json_str, json_tag};
use crate::portable::output_path::ensure_rooted;
use crate::{
    MediaInfoAudioStream, MediaInfoDetails, MediaInfoSubtitleStream, MediaInfoVideoStream,
    MediaProbe, MelcoraError, ProcessRequest, ProcessRunner, Result, ToolLocator,
};
use async_trait::async_trait;
use serde_json::Value;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

const ANALYZE_TIMEOUT: Duration = Duration::from_secs(120);
const SIZE_UNITS: &[&str] = &["Б", "КБ", "МБ", "ГБ", "ТБ", "ПБ"];

/// Реализация [`MediaProbe`] поверх `ffprobe`.
pub struct FfprobeMediaProbe {
    tool_locator: Arc<dyn ToolLocator>,
    process_runner: Arc<dyn ProcessRunner>,
}

impl std::fmt::Debug for FfprobeMediaProbe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FfprobeMediaProbe").finish_non_exhaustive()
    }
}

impl FfprobeMediaProbe {
    /// Создаёт новый сервис детального анализа медиафайлов.
    #[must_use]
    pub fn new(tool_locator: Arc<dyn ToolLocator>, process_runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            tool_locator,
            process_runner,
        }
    }
}

#[async_trait]
impl MediaProbe for FfprobeMediaProbe {
    async fn analyze(
        &self,
        file_path: &Path,
        cancellation_token: CancellationToken,
    ) -> Result<MediaInfoDetails> {
        if !file_path.is_file() {
            return Err(MelcoraError::PathNotFound {
                path: file_path.to_path_buf(),
            });
        }

        info!(path = %file_path.display(), "Запуск детального анализа MediaInfo");
        let ffprobe_path = self.tool_locator.ffprobe_path()?;

        let mut req = ProcessRequest::new(
            ffprobe_path,
            vec![
                "-v".to_owned(),
                "quiet".to_owned(),
                "-print_format".to_owned(),
                "json".to_owned(),
                "-show_format".to_owned(),
                "-show_streams".to_owned(),
                "-show_chapters".to_owned(),
                ensure_rooted(file_path),
            ],
        );
        req.timeout = Some(ANALYZE_TIMEOUT);

        let result = self
            .process_runner
            .run_structured(req, cancellation_token)
            .await
            .map_err(|err| {
                error!(error = %err, path = %file_path.display(), "Ошибка запуска ffprobe");
                err
            })?;

        if !result.is_success() || result.standard_output.trim().is_empty() {
            return Err(MelcoraError::ProcessFailed {
                executable: "ffprobe".to_owned(),
                exit_code: Some(result.exit_code),
                message: format!(
                    "Не удалось проанализировать файл средствами ffprobe. Код возврата: {}.",
                    result.exit_code
                ),
            });
        }

        let file_size_bytes = fs::metadata(file_path).map(|m| m.len()).unwrap_or(0);
        parse_ffprobe_report(file_path, file_size_bytes, &result.standard_output)
    }
}

/// Чистый разбор JSON-отчёта `ffprobe` в структуру [`MediaInfoDetails`].
pub fn parse_ffprobe_report(
    file_path: &Path,
    file_size_bytes: u64,
    json_output: &str,
) -> Result<MediaInfoDetails> {
    let root: Value = serde_json::from_str(json_output).map_err(|err| {
        warn!(error = %err, "Отчёт ffprobe содержит некорректный JSON");
        MelcoraError::ParseError {
            context: "ffprobe".to_owned(),
            message: format!("Некорректный JSON-отчёт: {err}"),
        }
    })?;

    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_owned();
    let file_size_formatted = format_file_size(file_size_bytes);
    let (format_name, duration_formatted, overall_bitrate_formatted) = read_format_summary(&root);

    let mut video_streams = Vec::new();
    let mut audio_streams = Vec::new();
    let mut subtitle_streams = Vec::new();

    if let Some(streams) = root.get("streams").and_then(Value::as_array) {
        for stream in streams {
            let codec_type = json_str(stream, "codec_type");
            if codec_type.eq_ignore_ascii_case("video") {
                video_streams.push(read_video_stream(stream));
            } else if codec_type.eq_ignore_ascii_case("audio") {
                audio_streams.push(read_audio_stream(stream));
            } else if codec_type.eq_ignore_ascii_case("subtitle") {
                subtitle_streams.push(MediaInfoSubtitleStream {
                    index: json_i64(stream, "index")
                        .and_then(|v| i32::try_from(v).ok())
                        .unwrap_or(-1),
                    codec: json_str(stream, "codec_name").to_owned(),
                    language: json_tag(stream, "language").to_owned(),
                    title: json_tag(stream, "title").to_owned(),
                });
            }
        }
    }

    let raw_json_report =
        serde_json::to_string_pretty(&root).unwrap_or_else(|_| json_output.to_owned());
    let formatted_text_report = build_text_report(
        &file_name,
        &file_size_formatted,
        &format_name,
        &duration_formatted,
        &overall_bitrate_formatted,
        &video_streams,
        &audio_streams,
        &subtitle_streams,
    );

    Ok(MediaInfoDetails {
        file_path: file_path.to_string_lossy().into_owned(),
        file_name,
        file_size_formatted,
        format_name,
        duration_formatted,
        overall_bitrate_formatted,
        video_streams,
        audio_streams,
        subtitle_streams,
        raw_json_report,
        formatted_text_report,
    })
}

fn read_format_summary(root: &Value) -> (String, String, String) {
    let Some(format) = root.get("format") else {
        return (
            "Неизвестно".to_owned(),
            "00:00:00".to_owned(),
            "Неизвестно".to_owned(),
        );
    };

    let long_name = json_str(format, "format_long_name");
    let format_name = if long_name.is_empty() {
        let short = json_str(format, "format_name");
        if short.is_empty() {
            "Неизвестно".to_owned()
        } else {
            short.to_owned()
        }
    } else {
        long_name.to_owned()
    };

    let duration_formatted = json_f64(format, "duration")
        .filter(|d| d.is_finite() && *d > 0.0)
        .map_or_else(|| "00:00:00".to_owned(), format_duration_hms);

    let overall_bitrate_formatted = json_f64(format, "bit_rate")
        .filter(|b| b.is_finite() && *b > 0.0)
        .map_or_else(|| "Неизвестно".to_owned(), format_bitrate_value);

    (format_name, duration_formatted, overall_bitrate_formatted)
}

fn read_video_stream(stream: &Value) -> MediaInfoVideoStream {
    let width = json_i64(stream, "width").unwrap_or(0);
    let height = json_i64(stream, "height").unwrap_or(0);
    let resolution = if width > 0 && height > 0 {
        format!("{width}x{height}")
    } else {
        "Неизвестно".to_owned()
    };

    MediaInfoVideoStream {
        index: json_i64(stream, "index")
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(-1),
        codec: json_str(stream, "codec_name").to_owned(),
        codec_long_name: json_str(stream, "codec_long_name").to_owned(),
        resolution,
        aspect_ratio: non_empty_or(json_str(stream, "display_aspect_ratio"), "—"),
        fps: parse_fps(json_str(stream, "r_frame_rate")),
        bitrate_formatted: format_opt_bitrate(json_f64(stream, "bit_rate")),
        pixel_format: non_empty_or(json_str(stream, "pix_fmt"), "—"),
        color_space: non_empty_or(json_str(stream, "color_space"), "—"),
        dynamic_range: detect_dynamic_range(stream),
    }
}

fn read_audio_stream(stream: &Value) -> MediaInfoAudioStream {
    let sample_rate = json_i64(stream, "sample_rate").unwrap_or(0);
    let sample_rate_formatted = if sample_rate > 0 {
        format!("{sample_rate} Гц")
    } else {
        "—".to_owned()
    };

    let channels = json_i64(stream, "channels").unwrap_or(0);

    MediaInfoAudioStream {
        index: json_i64(stream, "index")
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(-1),
        codec: json_str(stream, "codec_name").to_owned(),
        codec_long_name: json_str(stream, "codec_long_name").to_owned(),
        channels_formatted: format_channels(channels),
        sample_rate_formatted,
        bitrate_formatted: format_opt_bitrate(json_f64(stream, "bit_rate")),
        language: json_tag(stream, "language").to_owned(),
        title: json_tag(stream, "title").to_owned(),
    }
}

fn detect_dynamic_range(stream: &Value) -> String {
    let transfer = json_str(stream, "color_transfer");
    let primaries = json_str(stream, "color_primaries");

    // HLG определяется первым, чтобы bt2020 + arib-std-b67 не уходил в HDR10.
    if contains_ignore_ascii_case(transfer, "arib-std-b67") {
        "HLG".to_owned()
    } else if contains_ignore_ascii_case(transfer, "smpte2084")
        || contains_ignore_ascii_case(primaries, "bt2020")
    {
        "HDR10".to_owned()
    } else {
        "SDR".to_owned()
    }
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

fn parse_fps(rate: &str) -> String {
    let Some((num_str, den_str)) = rate.split_once('/') else {
        return "Неизвестно".to_owned();
    };

    let Ok(num) = num_str.trim().parse::<f64>() else {
        return "Неизвестно".to_owned();
    };
    let Ok(den) = den_str.trim().parse::<f64>() else {
        return "Неизвестно".to_owned();
    };
    if den <= 0.0 {
        return "Неизвестно".to_owned();
    }

    let fps = ((num / den) * 100.0).round() / 100.0;
    format!("{fps} FPS")
}

fn format_opt_bitrate(bits_per_sec: Option<f64>) -> String {
    bits_per_sec
        .filter(|b| b.is_finite() && *b > 0.0)
        .map_or_else(|| "Неизвестно".to_owned(), format_bitrate_value)
}

fn format_bitrate_value(bits_per_sec: f64) -> String {
    format!("{:.0} кб/с", (bits_per_sec / 1000.0).round())
}

fn format_channels(channels: i64) -> String {
    match channels {
        1 => "1.0 (Моно)".to_owned(),
        2 => "2.0 (Стерео)".to_owned(),
        6 => "5.1 (Объёмный)".to_owned(),
        8 => "7.1 (Объёмный)".to_owned(),
        0 => "—".to_owned(),
        n => format!("{n} каналов"),
    }
}

fn format_file_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 Б".to_owned();
    }

    let mut value = bytes as f64;
    let mut unit_idx = 0;
    while value >= 1024.0 && unit_idx < SIZE_UNITS.len() - 1 {
        value /= 1024.0;
        unit_idx += 1;
    }

    let rounded = (value * 100.0).round() / 100.0;
    format!("{rounded} {}", SIZE_UNITS[unit_idx])
}

fn format_duration_hms(seconds: f64) -> String {
    let total_secs = seconds.round().max(0.0) as u64;
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

fn non_empty_or(value: &str, fallback: &str) -> String {
    if value.is_empty() {
        fallback.to_owned()
    } else {
        value.to_owned()
    }
}

#[allow(clippy::too_many_arguments)]
fn build_text_report(
    file_name: &str,
    file_size: &str,
    format_name: &str,
    duration: &str,
    overall_bitrate: &str,
    video_streams: &[MediaInfoVideoStream],
    audio_streams: &[MediaInfoAudioStream],
    subtitle_streams: &[MediaInfoSubtitleStream],
) -> String {
    let mut sb = String::new();
    let _ = writeln!(sb, "=== MediaInfo отчёт: {file_name} ===");
    let _ = writeln!(sb, "Размер файла: {file_size}");
    let _ = writeln!(sb, "Контейнер: {format_name}");
    let _ = writeln!(sb, "Длительность: {duration}");
    let _ = writeln!(sb, "Общий битрейт: {overall_bitrate}");
    sb.push('\n');

    if !video_streams.is_empty() {
        sb.push_str("--- Видеопотоки ---\n");
        for v in video_streams {
            let _ = writeln!(
                sb,
                "[#0:{}] {} ({}) | Разрешение: {} | {} | Битрейт: {} | Цвет: {} ({})",
                v.index,
                v.codec.to_ascii_uppercase(),
                v.codec_long_name,
                v.resolution,
                v.fps,
                v.bitrate_formatted,
                v.dynamic_range,
                v.pixel_format
            );
        }
        sb.push('\n');
    }

    if !audio_streams.is_empty() {
        sb.push_str("--- Аудиодорожки ---\n");
        for a in audio_streams {
            let _ = writeln!(
                sb,
                "[#0:{}] {} | Каналы: {} | Дискретизация: {} | Битрейт: {} | Язык: {} | {}",
                a.index,
                a.codec.to_ascii_uppercase(),
                a.channels_formatted,
                a.sample_rate_formatted,
                a.bitrate_formatted,
                a.language,
                a.title
            );
        }
        sb.push('\n');
    }

    if !subtitle_streams.is_empty() {
        sb.push_str("--- Субтитры ---\n");
        for s in subtitle_streams {
            let _ = writeln!(
                sb,
                "[#0:{}] {} | Язык: {} | {}",
                s.index,
                s.codec.to_ascii_uppercase(),
                s.language,
                s.title
            );
        }
    }

    sb
}
