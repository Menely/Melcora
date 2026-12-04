//! Кодировщик аудио через `ffmpeg` (WAV, FLAC, OPUS, MP3, AC3, EAC3).

use crate::ffmpeg::runner_base::run_ffmpeg_job;
use crate::portable::output_path::{build_output_path_with_suffix, ensure_rooted};
use crate::{
    ConversionJob, ConversionProgress, ConversionResult, EncoderCategory, MediaEncoder,
    ProcessRunner, ProgressCallback, Result, ToolLocator, output_suffix, should_overwrite_existing,
};
use async_trait::async_trait;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const SUPPORTED_FORMATS: &[&str] = &["WAV", "FLAC", "OPUS", "MP3", "AC3", "EAC3"];

/// Кодировщик аудиоформатов на базе `ffmpeg`.
pub struct FfmpegAudioEncoder {
    tool_locator: Arc<dyn ToolLocator>,
    process_runner: Arc<dyn ProcessRunner>,
}

impl std::fmt::Debug for FfmpegAudioEncoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FfmpegAudioEncoder").finish_non_exhaustive()
    }
}

impl FfmpegAudioEncoder {
    /// Создаёт новый аудиокодировщик поверх локатора инструментов и запускателя процессов.
    #[must_use]
    pub fn new(tool_locator: Arc<dyn ToolLocator>, process_runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            tool_locator,
            process_runner,
        }
    }

    /// Строит итоговый путь выходного аудиофайла.
    #[must_use]
    pub fn build_output_path(job: &ConversionJob) -> PathBuf {
        let lower = job.target_format.to_ascii_lowercase();
        let ext = match lower.as_str() {
            "wav" | "flac" | "opus" | "mp3" | "ac3" | "eac3" => lower.as_str(),
            _ => "audio",
        };
        let overwrite = should_overwrite_existing(&job.encoder_settings);
        let suffix = output_suffix(&job.encoder_settings);
        build_output_path_with_suffix(
            &job.output_directory,
            &job.input_file_path,
            ext,
            suffix,
            overwrite,
        )
    }

    /// Формирует список аргументов `ffmpeg` для кодирования аудио с проверкой параметров по белому списку.
    #[must_use]
    pub fn build_arguments(job: &ConversionJob, output_path: &Path) -> Vec<String> {
        let mut args = vec![
            "-nostdin".to_owned(),
            "-hide_banner".to_owned(),
            "-loglevel".to_owned(),
            "error".to_owned(),
            "-stats".to_owned(),
            "-y".to_owned(),
            "-i".to_owned(),
            ensure_rooted(&job.input_file_path),
        ];

        let bitrate = job.encoder_settings.get("bitrate").map(String::as_str);
        let bit_depth = job.encoder_settings.get("bitDepth").map(String::as_str);
        let compression = job.encoder_settings.get("compression").map(String::as_str);

        match job.target_format.to_ascii_uppercase().as_str() {
            "WAV" => {
                let pcm_codec = match bit_depth {
                    Some("16-bit") => "pcm_s16le",
                    Some("32-bit Float") => "pcm_f32le",
                    _ => "pcm_s24le",
                };
                args.push("-acodec".to_owned());
                args.push(pcm_codec.to_owned());
            }
            "FLAC" => {
                args.push("-acodec".to_owned());
                args.push("flac".to_owned());
                if let Some(level_str) = compression
                    && let Ok(level) = level_str.trim().parse::<u8>()
                    && level <= 12
                {
                    args.push("-compression_level".to_owned());
                    args.push(level.to_string());
                }
            }
            "OPUS" => {
                let capped = if bitrate == Some("448k") {
                    Some("320k")
                } else {
                    bitrate
                };
                push_bitrate_codec(&mut args, "libopus", capped);
            }
            "MP3" => {
                let capped = if bitrate == Some("448k") {
                    Some("320k")
                } else {
                    bitrate
                };
                push_bitrate_codec(&mut args, "libmp3lame", capped);
            }
            "AC3" => push_bitrate_codec(&mut args, "ac3", bitrate),
            "EAC3" => push_bitrate_codec(&mut args, "eac3", bitrate),
            _ => {}
        }

        args.push(ensure_rooted(output_path));
        args
    }
}

#[async_trait]
impl MediaEncoder for FfmpegAudioEncoder {
    fn category(&self) -> EncoderCategory {
        EncoderCategory::Audio
    }

    fn supported_formats(&self) -> &[&'static str] {
        SUPPORTED_FORMATS
    }

    async fn encode(
        &self,
        job: ConversionJob,
        on_progress: ProgressCallback<ConversionProgress>,
        cancellation_token: CancellationToken,
    ) -> Result<ConversionResult> {
        run_ffmpeg_job(
            self.tool_locator.as_ref(),
            self.process_runner.as_ref(),
            job,
            on_progress,
            cancellation_token,
            Self::build_output_path,
            Self::build_arguments,
        )
        .await
    }
}

fn push_bitrate_codec(args: &mut Vec<String>, codec: &str, bitrate: Option<&str>) {
    args.push("-acodec".to_owned());
    args.push(codec.to_owned());

    if let Some(br) = bitrate
        && is_valid_bitrate(br)
    {
        args.push("-b:a".to_owned());
        args.push(br.to_owned());
    }
}

pub(crate) fn is_valid_bitrate(bitrate: &str) -> bool {
    if !(2..=8).contains(&bitrate.len()) {
        return false;
    }

    let bytes = bitrate.as_bytes();
    let suffix = bytes[bytes.len() - 1];
    if !matches!(suffix, b'k' | b'K' | b'm' | b'M') {
        return false;
    }

    bitrate[..bitrate.len() - 1]
        .parse::<u32>()
        .is_ok_and(|value| value > 0)
}
