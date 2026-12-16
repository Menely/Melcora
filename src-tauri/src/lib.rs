//! `Melcora` desktop application in Rust and Tauri v2:
//! portable shell, media tools, task schedulers, and IPC commands.

pub mod auth;
pub mod background_remover;
pub mod commands;
pub mod converter;
pub mod downloader;
pub mod encoders;
pub mod error;
pub mod extractor;
pub mod ffmpeg;
pub mod logging;
pub mod media_info;
pub mod mediainfo_native;
pub mod operations;
pub mod photo_master;
pub mod portable;
pub mod process;
pub mod settings;
pub mod state;
pub mod statistics;
pub mod tools;
pub mod transcoder;
pub mod window;

pub use auth::{AuthPreset, AuthStore};
pub use converter::{
    ConversionOptions, ConversionOrchestrator, ConversionPlan, FileCategory, build_conversion_plan,
    classify_category, format_size, is_supported_converter_file,
};
pub use downloader::{
    DownloadFlagsOptions, DownloadProgress, DownloadRequest, GroupedMediaFormats, MediaDownloader,
    SubtitleFormat, SubtitleFormatGroup, VideoFormat, VideoFormatGroup, VideoMetadata,
    YtdlpDownloader, audio_format_arg, audio_track_group_key, audio_track_name,
    build_download_flags, build_extra_flags, estimate_total_size_mb, format_download_progress,
    group_formats, normalize_language_code, parse_quality_for_sort, resolve_browser_name,
    video_quality_label, write_netrc,
};
pub use encoders::{
    ConversionJob, ConversionProgress, ConversionResult, EncoderCategory, ImageMagickEncoder,
    LibreOfficeEncoder, MediaEncoder, ProgressCallback, QaacEncoder, output_suffix,
    should_overwrite_existing,
};
pub use error::{MelcoraError, Result};
pub use extractor::{
    ExtractionFlags, ExtractionJob, ExtractionProgress, ExtractionResult, ExtractorFilterEngine,
    ExtractorTreeNode, FilterRuleMap, MediaStreamInfo, StreamExtractor, StreamKind,
    build_extraction_jobs, build_file_caption, collect_track_options, format_file_size,
    format_track_label, get_track_icon_glyph, normalize_language, resolve_file_glyph,
};
pub use ffmpeg::{
    FfmpegAudioEncoder, FfmpegStreamExtractor, FfmpegVideoEncoder, FfprobeMediaProbe,
    parse_ffprobe_report,
};
pub use logging::{
    DEFAULT_LOG_SOURCE, FileLogService, LogEntry, LogLevel, LogSink, LogSubscriber,
    install_crash_hook, tool_span, with_tool_log_context,
};
pub use media_info::{
    MediaInfoAudioStream, MediaInfoDetails, MediaInfoSubtitleStream, MediaInfoVideoStream,
    MediaProbe,
};
pub use portable::{AppPaths, PortablePaths, write_atomic};
pub use process::{
    OutputCallback, OutputEncoding, PauseController, ProcessOutput, ProcessRequest, ProcessRunner,
    SystemProcessRunner, current_pause_controller, with_pause_controller,
};
pub use settings::{AppSettings, CURRENT_SCHEMA_VERSION, DEFAULT_APP_NAME, SettingsStore};
pub use state::AppState;
pub use statistics::{DailyActivityPoint, StatisticsData, StatisticsStore, StatsOperationKind};
pub use tools::{
    PortableToolLocator, SystemTaskbarProgress, TaskbarProgress, TaskbarProgressState,
    ToolCategoryInfo, ToolDefinition, ToolLocator, all_tools, exe_file_name, find_tool_by_tag,
    home_categories, open_directory, open_file_location, resolve_log_source_from_target,
};

use tauri::{Manager, RunEvent};
use tracing::{error, info};

/// Returns the current `Melcora` application version.
#[must_use]
pub const fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Initializes application state, creates the main window, and runs the Tauri event loop.
pub fn run() {
    let app_state = AppState::initialize();
    logging::install_tracing_bridge(&app_state.log_service);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .setup(|app| {
            let handle = app.handle().clone();
            let state = app.state::<AppState>();
            state.bind_log_forwarding(handle.clone());
            info!("Starting Melcora shell (Rust + Tauri v2)");

            window::create_main_window(&handle, &state).map_err(|msg| {
                error!("{msg}");
                std::io::Error::other(msg)
            })?;

            let stats = std::sync::Arc::clone(&state.statistics);
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(err) = stats.register_session() {
                    tracing::warn!("Failed to record session start in statistics: {err}");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state_cmd,
            commands::tool_packages::get_tool_packages_cmd,
            commands::tool_packages::install_tool_package_cmd,
            commands::tool_packages::cancel_tool_package_cmd,
            commands::save_settings_cmd,
            commands::apply_appearance_cmd,
            commands::set_backdrop_image_cmd,
            commands::get_backdrop_image_data_cmd,
            commands::clear_backdrop_image_cmd,
            commands::get_logs_history_cmd,
            commands::get_statistics_cmd,
            commands::register_tool_launch_cmd,
            commands::reset_statistics_cmd,
            commands::pause_operation_cmd,
            commands::resume_operation_cmd,
            commands::cancel_operation_cmd,
            commands::shell::scan_paths_for_files_cmd,
            commands::shell::clear_temp_directory_cmd,
            commands::shell::open_path_in_shell_cmd,
            commands::windows::open_detached_tool_window_cmd,
            commands::windows::reattach_tool_window_cmd,
            commands::windows::open_media_info_window_cmd,
            commands::windows::window_show_cmd,
            commands::windows::window_minimize_cmd,
            commands::windows::window_toggle_maximize_cmd,
            commands::windows::window_close_cmd,
            commands::converter::build_conversion_plan_cmd,
            commands::converter::start_conversion_cmd,
            commands::extractor::probe_extractor_file_cmd,
            commands::extractor::apply_extractor_filters_cmd,
            commands::extractor::start_extraction_cmd,
            commands::downloader::analyze_download_url_cmd,
            commands::downloader::start_download_cmd,
            commands::downloader::get_auth_state_cmd,
            commands::downloader::save_auth_state_cmd,
            commands::downloader::format_download_summary_cmd,
            commands::mediainfo::analyze_media_info_cmd,
            commands::transcoder::start_transcoding_cmd,
            commands::photo_master::start_photo_master_cmd,
            commands::background_remover::list_bg_models_cmd,
            commands::background_remover::download_bg_model_cmd,
            commands::background_remover::delete_bg_model_cmd,
            commands::background_remover::start_background_removal_cmd,
            commands::mediainfo::analyze_native_media_info_cmd,
        ]);

    let app = match builder.build(tauri::generate_context!()) {
        Ok(instance) => instance,
        Err(err) => {
            error!("Failed to build Tauri application: {err}");
            return;
        }
    };

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event
            && let Some(state) = app_handle.try_state::<AppState>()
        {
            state.operations.cancel_all_operations();
            let elapsed = state.started_at.elapsed();
            let _ = state.statistics.add_time_in_app(elapsed);
            let _ = state.settings.save();
            info!(secs = elapsed.as_secs(), "Shutting down Melcora");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn app_version_is_non_empty() {
        assert_eq!(app_version(), "0.0.1");
    }

    #[test]
    fn conversion_job_and_progress_preserve_invariants() {
        let job = ConversionJob::create("D:/in.wav", "D:/out", "FLAC", None);
        assert_eq!(job.target_format, "FLAC");
        assert!(job.encoder_settings.is_empty());

        let clamped = ConversionProgress::new(job.id, "in.wav", 142.5, 0, 1);
        assert!((clamped.percent_complete - 100.0).abs() < f64::EPSILON);

        let nan_progress = ConversionProgress::new(job.id, "in.wav", f64::NAN, 0, 1);
        assert!(nan_progress.percent_complete.abs() < f64::EPSILON);

        let ok = ConversionResult::success(job.id, "D:/out/in.flac", Duration::from_secs(2));
        assert!(ok.is_success);
        assert!(ok.error_message.is_none());

        let err = ConversionResult::failure(job.id, "failure", Duration::from_secs(1));
        assert!(!err.is_success);
        assert!(err.output_file_path.is_none());
    }

    #[test]
    fn extraction_job_distinguishes_none_and_empty_selection() {
        let flags = ExtractionFlags::default();

        let all_streams = ExtractionJob::create("D:/video.mkv", "D:/out", flags, None, None);
        assert!(all_streams.selected_streams.is_none());

        let nothing_selected =
            ExtractionJob::create("D:/video.mkv", "D:/out", flags, Some(Vec::new()), None);
        assert_eq!(nothing_selected.selected_streams, Some(Vec::new()));
    }

    #[test]
    fn stream_kind_parses_case_insensitively() {
        assert_eq!(
            StreamKind::from_ffprobe_str(" Video "),
            Some(StreamKind::Video)
        );
        assert_eq!(
            StreamKind::from_ffprobe_str("AUDIO"),
            Some(StreamKind::Audio)
        );
        assert_eq!(
            StreamKind::from_ffprobe_str("Subtitle"),
            Some(StreamKind::Subtitle)
        );
        assert_eq!(
            StreamKind::from_ffprobe_str("attachment"),
            Some(StreamKind::Attachment)
        );
        assert_eq!(StreamKind::from_ffprobe_str("data"), None);
    }

    #[test]
    fn video_format_group_prefers_russian_audio_when_prefer_m4a() {
        let eng = VideoFormat {
            format_id: "140".to_owned(),
            extension: "m4a".to_owned(),
            language: "en".to_owned(),
            ..Default::default()
        };
        let rus = VideoFormat {
            format_id: "251".to_owned(),
            extension: "webm".to_owned(),
            language: "RU-ru".to_owned(),
            ..Default::default()
        };

        let group = VideoFormatGroup::new("Audio", vec![eng, rus], true);
        assert_eq!(
            group.selected_format().map(|f| f.format_id.as_str()),
            Some("251")
        );
    }

    #[test]
    fn video_format_group_prefers_mp4_for_video_and_supports_separator() {
        let webm = VideoFormat {
            format_id: "248".to_owned(),
            extension: "webm".to_owned(),
            ..Default::default()
        };
        let mp4 = VideoFormat {
            format_id: "137".to_owned(),
            extension: "MP4".to_owned(),
            ..Default::default()
        };

        let group = VideoFormatGroup::new("1080p", vec![webm, mp4], false);
        assert_eq!(
            group.selected_format().map(|f| f.format_id.as_str()),
            Some("137")
        );

        let sep = VideoFormatGroup::separator("Audio tracks");
        assert!(sep.is_separator);
        assert!(sep.selected_format().is_none());
    }

    #[test]
    fn subtitle_format_group_prefers_srt_then_vtt() {
        let ass = SubtitleFormat {
            language_code: "ru".to_owned(),
            name: "Russian".to_owned(),
            ext: "ass".to_owned(),
            is_auto_generated: false,
        };
        let vtt = SubtitleFormat {
            language_code: "ru".to_owned(),
            name: "Russian".to_owned(),
            ext: "vtt".to_owned(),
            is_auto_generated: false,
        };
        let srt = SubtitleFormat {
            language_code: "ru".to_owned(),
            name: "Russian".to_owned(),
            ext: "SRT".to_owned(),
            is_auto_generated: false,
        };

        let group = SubtitleFormatGroup::new("ru", vec![ass, vtt, srt]);
        assert_eq!(group.selected_format().map(|f| f.ext.as_str()), Some("SRT"));
    }

    #[test]
    fn auth_preset_deserializes_from_csharp_pascal_case_fixture() {
        let json = r#"{
          "Name": "Primary",
          "Url": "https://example.com",
          "Login": "leo",
          "Password": "v2:abc"
        }"#;

        let parsed: std::result::Result<AuthPreset, _> = serde_json::from_str(json);
        assert!(parsed.is_ok());
        if let Ok(preset) = parsed {
            assert_eq!(preset.name, "Primary");
            assert_eq!(preset.login, "leo");
            assert_eq!(preset.password, "v2:abc");
        }
    }
}
