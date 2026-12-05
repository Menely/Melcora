//! Video container remuxing via `ffmpeg` without re-encoding the video stream.

use crate::ffmpeg::runner_base::{probe_primary_video_codec, run_ffmpeg_job};
use crate::portable::output_path::{build_output_path_with_suffix, ensure_rooted};
use crate::{
    ConversionJob, ConversionProgress, ConversionResult, EncoderCategory, MediaEncoder,
    ProcessRunner, ProgressCallback, Result, ToolLocator, output_suffix, should_overwrite_existing,
};
use async_trait::async_trait;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const SUPPORTED_FORMATS: &[&str] = &["MKV", "MP4", "MOV", "WEBM", "AVI", "M4V", "TS"];

/// Video container remuxing encoder backed by `ffmpeg`.
pub struct FfmpegVideoEncoder {
    tool_locator: Arc<dyn ToolLocator>,
    process_runner: Arc<dyn ProcessRunner>,
}

impl std::fmt::Debug for FfmpegVideoEncoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FfmpegVideoEncoder").finish_non_exhaustive()
    }
}

impl FfmpegVideoEncoder {
    /// Creates a new video container encoder.
    #[must_use]
    pub fn new(tool_locator: Arc<dyn ToolLocator>, process_runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            tool_locator,
            process_runner,
        }
    }

    /// Builds the final output video file path.
    #[must_use]
    pub fn build_output_path(job: &ConversionJob) -> PathBuf {
        let lower = job.target_format.to_ascii_lowercase();
        let ext = match lower.as_str() {
            "mkv" | "mp4" | "mov" | "webm" | "avi" | "m4v" | "ts" => lower.as_str(),
            _ => "mp4",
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

    /// Builds `ffmpeg` arguments for converting the video container, audio, and subtitles.
    #[must_use]
    pub fn build_arguments(job: &ConversionJob, output_path: &Path) -> Vec<String> {
        Self::build_arguments_with_codec(job, output_path, None)
    }

    /// Builds `ffmpeg` arguments taking the known source video stream codec into account.
    #[must_use]
    pub fn build_arguments_with_codec(
        job: &ConversionJob,
        output_path: &Path,
        video_codec: Option<&str>,
    ) -> Vec<String> {
        let audio_mode = resolve_video_audio_mode(job);
        let audio_codec = resolve_video_audio_codec(job);
        let subtitle_mode = resolve_video_subtitle_mode(job);
        let subtitle_codec = resolve_video_subtitle_codec(job);
        let target = job.target_format.to_ascii_uppercase();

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

        match target.as_str() {
            // WebM does not support H.264/HEVC/AAC; transcode video to VP9 and audio to Opus.
            "WEBM" => {
                args.extend([
                    "-map".to_owned(),
                    "0:v:0?".to_owned(),
                    "-map".to_owned(),
                    "0:a?".to_owned(),
                    "-c:v".to_owned(),
                    "libvpx-vp9".to_owned(),
                    "-crf".to_owned(),
                    "30".to_owned(),
                    "-b:v".to_owned(),
                    "0".to_owned(),
                ]);
                if audio_mode == VideoAudioMode::Strip {
                    args.push("-an".to_owned());
                } else {
                    args.extend([
                        "-c:a".to_owned(),
                        "libopus".to_owned(),
                        "-b:a".to_owned(),
                        "192k".to_owned(),
                    ]);
                }
                match subtitle_mode {
                    VideoSubtitleMode::Convert => {
                        args.extend([
                            "-map".to_owned(),
                            "0:s?".to_owned(),
                            "-c:s".to_owned(),
                            "webvtt".to_owned(),
                        ]);
                    }
                    _ => {
                        args.push("-sn".to_owned());
                    }
                }
            }
            // MP4, MOV, and M4V accept the primary video stream, audio, and text subtitles as mov_text.
            "MP4" | "MOV" | "M4V" => {
                args.extend([
                    "-map".to_owned(),
                    "0:v:0?".to_owned(),
                    "-map".to_owned(),
                    "0:a?".to_owned(),
                    "-c:v".to_owned(),
                    "copy".to_owned(),
                ]);
                push_audio_mode_args(&mut args, audio_mode, audio_codec);
                match subtitle_mode {
                    VideoSubtitleMode::Strip => args.push("-sn".to_owned()),
                    VideoSubtitleMode::Copy | VideoSubtitleMode::Convert => {
                        args.extend([
                            "-map".to_owned(),
                            "0:s?".to_owned(),
                            "-c:s".to_owned(),
                            "mov_text".to_owned(),
                        ]);
                    }
                }
                args.extend(["-movflags".to_owned(), "+faststart".to_owned()]);
            }
            // AVI and TS: copy the primary video stream; for AVI with H.264/HEVC add the Annex B BSF,
            // TS supports copying subtitles, while AVI containers do not support subtitles or Opus.
            "AVI" | "TS" => {
                args.extend([
                    "-map".to_owned(),
                    "0:v:0?".to_owned(),
                    "-map".to_owned(),
                    "0:a?".to_owned(),
                    "-c:v".to_owned(),
                    "copy".to_owned(),
                ]);
                if target == "AVI"
                    && let Some(codec) = video_codec
                {
                    if codec.eq_ignore_ascii_case("h264") {
                        args.extend(["-bsf:v".to_owned(), "h264_mp4toannexb".to_owned()]);
                    } else if codec.eq_ignore_ascii_case("hevc")
                        || codec.eq_ignore_ascii_case("h265")
                    {
                        args.extend(["-bsf:v".to_owned(), "hevc_mp4toannexb".to_owned()]);
                    }
                }
                let effective_audio_codec = if target == "AVI" && audio_codec == "OPUS" {
                    "MP3"
                } else {
                    audio_codec
                };
                push_audio_mode_args(&mut args, audio_mode, effective_audio_codec);
                if target == "TS" && subtitle_mode == VideoSubtitleMode::Copy {
                    args.extend([
                        "-map".to_owned(),
                        "0:s?".to_owned(),
                        "-c:s".to_owned(),
                        "copy".to_owned(),
                    ]);
                } else {
                    args.push("-sn".to_owned());
                }
            }
            // MKV supports all media streams and attachments (excluding data/tmcd tracks that break the muxer),
            // as well as subtitle conversion to SRT/ASS/WebVTT.
            _ => {
                match subtitle_mode {
                    VideoSubtitleMode::Strip => {
                        args.extend([
                            "-map".to_owned(),
                            "0:v?".to_owned(),
                            "-map".to_owned(),
                            "0:a?".to_owned(),
                            "-map".to_owned(),
                            "0:t?".to_owned(),
                            "-c:v".to_owned(),
                            "copy".to_owned(),
                            "-c:t".to_owned(),
                            "copy".to_owned(),
                            "-sn".to_owned(),
                        ]);
                    }
                    VideoSubtitleMode::Convert => {
                        let mkv_sub_codec = if subtitle_codec == "mov_text" {
                            "srt"
                        } else {
                            subtitle_codec
                        };
                        args.extend([
                            "-map".to_owned(),
                            "0:v?".to_owned(),
                            "-map".to_owned(),
                            "0:a?".to_owned(),
                            "-map".to_owned(),
                            "0:s?".to_owned(),
                            "-map".to_owned(),
                            "0:t?".to_owned(),
                            "-c:v".to_owned(),
                            "copy".to_owned(),
                            "-c:t".to_owned(),
                            "copy".to_owned(),
                            "-c:s".to_owned(),
                            mkv_sub_codec.to_owned(),
                        ]);
                    }
                    VideoSubtitleMode::Copy => {
                        args.extend([
                            "-map".to_owned(),
                            "0:v?".to_owned(),
                            "-map".to_owned(),
                            "0:a?".to_owned(),
                            "-map".to_owned(),
                            "0:s?".to_owned(),
                            "-map".to_owned(),
                            "0:t?".to_owned(),
                            "-c:v".to_owned(),
                            "copy".to_owned(),
                            "-c:t".to_owned(),
                            "copy".to_owned(),
                            "-c:s".to_owned(),
                            "copy".to_owned(),
                        ]);
                    }
                }
                push_audio_mode_args(&mut args, audio_mode, audio_codec);
            }
        }

        args.push(ensure_rooted(output_path));
        args
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VideoAudioMode {
    Copy,
    Transcode,
    Strip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VideoSubtitleMode {
    Copy,
    Convert,
    Strip,
}

fn resolve_video_audio_mode(job: &ConversionJob) -> VideoAudioMode {
    if let Some(mode) = job.encoder_settings.get("audioMode") {
        if mode.eq_ignore_ascii_case("transcode") || mode.eq_ignore_ascii_case("aac") {
            return VideoAudioMode::Transcode;
        }
        if mode.eq_ignore_ascii_case("none") || mode.eq_ignore_ascii_case("strip") {
            return VideoAudioMode::Strip;
        }
        return VideoAudioMode::Copy;
    }

    if let Some(copy_audio) = job.encoder_settings.get("copyAudio") {
        if copy_audio.eq_ignore_ascii_case("true") {
            return VideoAudioMode::Copy;
        }
        return VideoAudioMode::Strip;
    }

    VideoAudioMode::Copy
}

fn resolve_video_audio_codec(job: &ConversionJob) -> &'static str {
    let raw = job
        .encoder_settings
        .get("videoAudioFormat")
        .map(String::as_str)
        .unwrap_or("AAC");
    match raw.trim().to_ascii_uppercase().as_str() {
        "OPUS" => "OPUS",
        "MP3" => "MP3",
        "AC3" => "AC3",
        "EAC3" => "EAC3",
        "FLAC" => "FLAC",
        _ => "AAC",
    }
}

fn resolve_video_subtitle_mode(job: &ConversionJob) -> VideoSubtitleMode {
    let Some(mode) = job.encoder_settings.get("subtitleMode") else {
        return VideoSubtitleMode::Copy;
    };
    if mode.eq_ignore_ascii_case("convert") {
        VideoSubtitleMode::Convert
    } else if mode.eq_ignore_ascii_case("none") || mode.eq_ignore_ascii_case("strip") {
        VideoSubtitleMode::Strip
    } else {
        VideoSubtitleMode::Copy
    }
}

fn resolve_video_subtitle_codec(job: &ConversionJob) -> &'static str {
    let raw = job
        .encoder_settings
        .get("subtitleFormat")
        .map(String::as_str)
        .unwrap_or("SRT");
    match raw.trim().to_ascii_uppercase().as_str() {
        "ASS" => "ass",
        "WEBVTT" | "VTT" => "webvtt",
        "MOV_TEXT" => "mov_text",
        _ => "srt",
    }
}

fn push_audio_mode_args(args: &mut Vec<String>, mode: VideoAudioMode, audio_format: &str) {
    match mode {
        VideoAudioMode::Copy => {
            args.extend(["-c:a".to_owned(), "copy".to_owned()]);
        }
        VideoAudioMode::Transcode => match audio_format {
            "OPUS" => args.extend([
                "-c:a".to_owned(),
                "libopus".to_owned(),
                "-b:a".to_owned(),
                "192k".to_owned(),
            ]),
            "MP3" => args.extend([
                "-c:a".to_owned(),
                "libmp3lame".to_owned(),
                "-b:a".to_owned(),
                "256k".to_owned(),
            ]),
            "AC3" => args.extend([
                "-c:a".to_owned(),
                "ac3".to_owned(),
                "-b:a".to_owned(),
                "384k".to_owned(),
            ]),
            "EAC3" => args.extend([
                "-c:a".to_owned(),
                "eac3".to_owned(),
                "-b:a".to_owned(),
                "384k".to_owned(),
            ]),
            "FLAC" => args.extend(["-c:a".to_owned(), "flac".to_owned()]),
            _ => args.extend([
                "-c:a".to_owned(),
                "aac".to_owned(),
                "-b:a".to_owned(),
                "192k".to_owned(),
            ]),
        },
        VideoAudioMode::Strip => {
            args.push("-an".to_owned());
        }
    }
}

#[async_trait]
impl MediaEncoder for FfmpegVideoEncoder {
    fn category(&self) -> EncoderCategory {
        EncoderCategory::Video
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
        let video_codec =
            if job.target_format.eq_ignore_ascii_case("AVI") && job.input_file_path.is_file() {
                probe_primary_video_codec(
                    self.tool_locator.as_ref(),
                    self.process_runner.as_ref(),
                    &job.input_file_path,
                    &cancellation_token,
                )
                .await?
            } else {
                None
            };

        run_ffmpeg_job(
            self.tool_locator.as_ref(),
            self.process_runner.as_ref(),
            job,
            on_progress,
            cancellation_token,
            Self::build_output_path,
            move |j, out| Self::build_arguments_with_codec(j, out, video_codec.as_deref()),
        )
        .await
    }
}
