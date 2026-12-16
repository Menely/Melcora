//! Integration tests for the `melcora-services` application layer
//! using real C# fixtures for settings, statistics, auth, and streams.

use async_trait::async_trait;
use melcora_lib::{
    AppPaths, ConversionJob, ConversionProgress, ConversionResult, EncoderCategory,
    ExtractionFlags, MediaEncoder, MediaStreamInfo, ProgressCallback, Result, SubtitleFormat,
    TaskbarProgress, TaskbarProgressState, VideoFormat, VideoMetadata,
};
use melcora_lib::{
    AppSettings, AuthStore, CURRENT_SCHEMA_VERSION, ConversionOptions, ConversionOrchestrator,
    DEFAULT_APP_NAME, DownloadFlagsOptions, ExtractorFilterEngine, ExtractorTreeNode,
    SettingsStore, StatisticsStore, all_tools, build_conversion_plan, build_download_flags,
    build_extra_flags, build_extraction_jobs, estimate_total_size_mb, find_tool_by_tag,
    format_download_progress, group_formats, home_categories, normalize_language_code,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

struct TestAppPaths {
    data_dir: PathBuf,
    temp_dir: PathBuf,
}

impl TestAppPaths {
    fn create_arc(root: &Path) -> Arc<dyn AppPaths> {
        let data_dir = root.join("data");
        let temp_dir = root.join("temp");
        let _ = fs::create_dir_all(&data_dir);
        let _ = fs::create_dir_all(&temp_dir);
        Arc::new(Self { data_dir, temp_dir })
    }
}

impl AppPaths for TestAppPaths {
    fn data_directory(&self) -> &Path {
        &self.data_dir
    }

    fn temp_directory(&self) -> &Path {
        &self.temp_dir
    }
}

#[derive(Default)]
struct MockTaskbar {
    states: Mutex<Vec<TaskbarProgressState>>,
}

impl TaskbarProgress for MockTaskbar {
    fn set_progress_value(&self, _current: u64, _total: u64) {}

    fn set_progress_percent(&self, _percent: f64) {}

    fn set_progress_state(&self, state: TaskbarProgressState) {
        if let Ok(mut guard) = self.states.lock() {
            guard.push(state);
        }
    }

    fn reset(&self) {
        if let Ok(mut guard) = self.states.lock() {
            guard.push(TaskbarProgressState::NoProgress);
        }
    }
}

struct MockEncoder {
    cat: EncoderCategory,
    formats: &'static [&'static str],
    seen_jobs: Mutex<Vec<ConversionJob>>,
}

impl MockEncoder {
    fn create_arc(cat: EncoderCategory, formats: &'static [&'static str]) -> Arc<Self> {
        Arc::new(Self {
            cat,
            formats,
            seen_jobs: Mutex::new(Vec::new()),
        })
    }
}

#[async_trait]
impl MediaEncoder for MockEncoder {
    fn category(&self) -> EncoderCategory {
        self.cat
    }

    fn supported_formats(&self) -> &[&'static str] {
        self.formats
    }

    async fn encode(
        &self,
        job: ConversionJob,
        on_progress: ProgressCallback<ConversionProgress>,
        _cancellation_token: CancellationToken,
    ) -> Result<ConversionResult> {
        let job_id = job.id;
        let out_path = job.output_directory.join("out.bin");
        if let Ok(mut guard) = self.seen_jobs.lock() {
            guard.push(job);
        }
        on_progress(ConversionProgress::new(job_id, "file", 50.0, 0, 1));
        Ok(ConversionResult::success(
            job_id,
            out_path,
            Duration::from_millis(5),
        ))
    }
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
}

#[test]
fn settings_load_and_migrate_all_fixture_versions() {
    let dir = TempDir::new().ok();
    assert!(dir.is_some());
    let Some(dir) = dir else {
        return;
    };

    let paths = TestAppPaths::create_arc(dir.path());
    for fixture in [
        "settings_v0_legacy.json",
        "settings_v2_anvil.json",
        "settings_v3_current.json",
    ] {
        let raw = fs::read_to_string(fixtures_dir().join(fixture));
        assert!(raw.is_ok(), "failed to read fixture {fixture}");
        if let Ok(content) = raw {
            let target = paths.data_directory().join("settings.json");
            assert!(fs::write(&target, content).is_ok());

            let store = SettingsStore::load(&paths);
            let snapshot = store.snapshot();
            assert_eq!(snapshot.schema_version, CURRENT_SCHEMA_VERSION);
            assert_eq!(snapshot.app_name, DEFAULT_APP_NAME);
            assert!((0..=2).contains(&snapshot.selected_theme_index));
            assert!((0..=3).contains(&snapshot.selected_backdrop_index));
            if fixture == "settings_v2_anvil.json" {
                assert_eq!(snapshot.selected_theme_index, 2);
                assert_eq!(snapshot.selected_backdrop_index, 0);
                assert_eq!(snapshot.window_width, 1440);
            } else if fixture == "settings_v3_current.json" {
                assert_eq!(snapshot.window_width, 1200);
            }
        }
    }
}

#[test]
fn statistics_reads_csharp_ticks_fixture_and_accumulates() {
    let dir = TempDir::new().ok();
    assert!(dir.is_some());
    let Some(dir) = dir else {
        return;
    };

    let paths = TestAppPaths::create_arc(dir.path());
    let raw = fs::read_to_string(fixtures_dir().join("statistics_sample.json"));
    assert!(raw.is_ok());
    if let Ok(content) = raw {
        let target = paths.data_directory().join("statistics.json");
        assert!(fs::write(&target, content).is_ok());
    }

    let store = StatisticsStore::load(&paths);
    let initial = store.snapshot();
    assert_eq!(initial.total_tool_launches, 42);
    assert_eq!(initial.total_processed_files, 128);
    assert_eq!(initial.total_time(), Duration::from_secs(3600));

    assert!(store.register_tool_launch().is_ok());
    assert!(store.add_processed_files(2).is_ok());
    assert!(store.add_time_in_app(Duration::from_secs(30)).is_ok());

    let updated = store.snapshot();
    assert_eq!(updated.total_tool_launches, 43);
    assert_eq!(updated.total_processed_files, 130);
    assert_eq!(updated.total_time(), Duration::from_secs(3630));
    assert!(updated.first_seen_date.is_some());
    assert_eq!(updated.daily_activity.len(), 1);

    assert!(store.register_session().is_ok());
    assert!(store.register_tool_launch_for(Some("Converter")).is_ok());
    assert!(
        store
            .record_operation_batch(
                melcora_lib::StatsOperationKind::Conversion,
                3,
                1,
                4096,
                &[("Video", 2), ("Audio", 1)],
            )
            .is_ok()
    );
    let detailed = store.snapshot();
    assert_eq!(detailed.session_count, 1);
    assert_eq!(detailed.total_conversions, 3);
    assert_eq!(detailed.total_success_jobs, 5);
    assert_eq!(detailed.total_failed_jobs, 1);
    assert_eq!(detailed.total_processed_bytes, 4096);
    assert_eq!(detailed.tool_launches_by_tag.get("Converter"), Some(&1));
    assert_eq!(detailed.files_by_category.get("Video"), Some(&2));
    assert_eq!(detailed.files_by_category.get("Audio"), Some(&1));
}

#[test]
fn auth_store_decrypts_csharp_fixture_and_roundtrips_netrc_flags() {
    let dir = TempDir::new().ok();
    assert!(dir.is_some());
    let Some(dir) = dir else {
        return;
    };

    let paths = TestAppPaths::create_arc(dir.path());
    let auth_json = fs::read(fixtures_dir().join("auth_presets_sample.json"));
    let auth_key = fs::read(fixtures_dir().join("auth_data_key.txt"));
    assert!(auth_json.is_ok() && auth_key.is_ok());
    if let (Ok(json), Ok(key)) = (auth_json, auth_key) {
        assert!(fs::write(paths.data_directory().join("auth_data.json"), json).is_ok());
        assert!(fs::write(paths.data_directory().join("auth_data.key"), key).is_ok());
    }

    let store = AuthStore::load(&paths);
    let (presets, selected_idx) = store.snapshot();
    assert!(!presets.is_empty());
    assert_eq!(selected_idx, 0);

    let flags = build_extra_flags(paths.data_directory(), &store, true, true, 0);
    assert!(flags.contains("--netrc-location"));
    assert!(flags.contains("--cookies-from-browser chrome"));

    let dl_flags = build_download_flags(
        paths.data_directory(),
        &store,
        &DownloadFlagsOptions {
            download_type_index: 2,
            video_extension: Some("mp4"),
            subtitle_language: Some("ru"),
            subtitle_is_auto: false,
            pack_subs_into_mkv: true,
            embed_metadata: true,
            is_auth_enabled: true,
            use_browser_cookies: false,
            selected_browser_index: 0,
        },
    );
    assert!(dl_flags.contains("--concurrent-fragments 4"));
    assert!(dl_flags.contains("--write-subs --sub-langs ru"));
    assert!(dl_flags.contains("--convert-subs srt"));
    assert!(dl_flags.contains("--merge-output-format mkv --embed-subs"));
    assert!(dl_flags.contains("--embed-metadata --embed-thumbnail"));
}

#[test]
fn registry_contains_transcoder_photomaster_background_remover_and_six_stubs() {
    let tools = all_tools();
    let active_count = tools.iter().filter(|tool| tool.is_available).count();
    let stub_count = tools.iter().filter(|tool| !tool.is_available).count();

    assert_eq!(active_count, 10);
    assert_eq!(stub_count, 6);
    assert!(find_tool_by_tag("Transcoder").is_some_and(|tool| tool.is_available));
    assert!(find_tool_by_tag("PhotoMaster").is_some_and(|tool| tool.is_available));
    assert!(find_tool_by_tag("BackgroundRemover").is_some_and(|tool| tool.is_available));
    assert!(find_tool_by_tag("converter").is_some());
    assert!(find_tool_by_tag("Analytics").is_some());
    assert!(find_tool_by_tag("PdfMaster").is_some());
    assert!(!home_categories().is_empty());
}

#[tokio::test]
async fn conversion_plan_and_orchestrator_route_by_category() {
    let dir = TempDir::new().ok();
    assert!(dir.is_some());
    let Some(dir) = dir else {
        return;
    };

    let video_file = dir.path().join("clip.mkv");
    let audio_file = dir.path().join("song.wav");
    let image_file = dir.path().join("pic.png");
    let missing_file = dir.path().join("absent.mp4");
    for existing in [&video_file, &audio_file, &image_file] {
        assert!(fs::write(existing, b"stub").is_ok());
    }

    let mut options = ConversionOptions::from_settings(dir.path(), &AppSettings::default());
    options.video_audio_copy_index = 1;
    let plan = build_conversion_plan(
        &[video_file, audio_file, image_file, missing_file.clone()],
        &options,
    );
    assert_eq!(plan.missing_files, vec![missing_file]);
    assert_eq!(plan.total_jobs(), 3);
    assert_eq!(plan.video_jobs.len(), 1);
    assert_eq!(plan.audio_jobs.len(), 1);
    assert_eq!(plan.image_jobs.len(), 1);
    assert_eq!(
        plan.video_jobs[0]
            .encoder_settings
            .get("audioMode")
            .map(String::as_str),
        Some("transcode")
    );
    assert_eq!(
        plan.video_jobs[0]
            .encoder_settings
            .get("videoAudioFormat")
            .map(String::as_str),
        Some("AAC")
    );
    assert_eq!(
        plan.video_jobs[0]
            .encoder_settings
            .get("overwriteExisting")
            .map(String::as_str),
        Some("true")
    );

    let video_enc = MockEncoder::create_arc(EncoderCategory::Video, &["MKV", "MP4"]);
    let audio_enc = MockEncoder::create_arc(EncoderCategory::Audio, &["AAC", "QAAC", "FLAC"]);
    let image_enc = MockEncoder::create_arc(EncoderCategory::Image, &["JPG", "PNG"]);
    let taskbar = Arc::new(MockTaskbar::default());
    let paths = TestAppPaths::create_arc(dir.path());
    let stats = Arc::new(StatisticsStore::load(&paths));

    let orchestrator = ConversionOrchestrator::new(
        vec![video_enc.clone(), audio_enc.clone(), image_enc.clone()],
        taskbar.clone(),
        Some(stats.clone()),
    );

    let progress_events = Arc::new(Mutex::new(Vec::new()));
    let progress_clone = Arc::clone(&progress_events);
    let cb: ProgressCallback<ConversionProgress> = Arc::new(move |report| {
        if let Ok(mut guard) = progress_clone.lock() {
            guard.push(report);
        }
    });

    let results = orchestrator
        .execute_plan(&plan, cb, CancellationToken::new())
        .await;
    assert!(results.is_ok());
    if let Ok(res_list) = results {
        assert_eq!(res_list.len(), 3);
        assert!(res_list.iter().all(|item| item.is_success));
        assert!(res_list.iter().all(|item| item.input_file_path.is_some()));
    }

    assert_eq!(stats.snapshot().total_processed_files, 3);
    if let Ok(events) = progress_events.lock() {
        assert!(!events.is_empty());
        assert!(events.iter().all(|ev| ev.overall_percent.is_some()));
        assert!(events.iter().all(|ev| ev.input_file_path.is_some()));
        let mut prev = 0.0_f64;
        for ev in events.iter() {
            let cur = ev.overall_percent.unwrap_or(0.0);
            assert!(
                cur + 1e-6 >= prev,
                "overall_percent decreased: {prev} -> {cur}"
            );
            prev = cur;
        }
    }
    assert!(
        taskbar
            .states
            .lock()
            .is_ok_and(|states| states.last() == Some(&TaskbarProgressState::NoProgress))
    );
}

#[test]
fn extractor_tree_tristate_and_filter_engine_behave_accurately() {
    let streams = vec![
        MediaStreamInfo {
            index: 0,
            stream_type: "video".to_string(),
            codec: "h264".to_string(),
            width: 1920,
            height: 1080,
            ..MediaStreamInfo::default()
        },
        MediaStreamInfo {
            index: 1,
            stream_type: "audio".to_string(),
            codec: "aac".to_string(),
            language: "rus".to_string(),
            channels: 2,
            title: "Dubbing".to_string(),
            ..MediaStreamInfo::default()
        },
        MediaStreamInfo {
            index: 2,
            stream_type: "audio".to_string(),
            codec: "flac".to_string(),
            language: "jpn".to_string(),
            channels: 2,
            ..MediaStreamInfo::default()
        },
    ];

    let mut node = ExtractorTreeNode::from_probed_streams("episode.mkv", streams);
    assert_eq!(node.check_state, Some(false));

    node.set_track_checked(1, true);
    assert_eq!(node.check_state, None);

    node.set_file_checked(true);
    assert_eq!(node.check_state, Some(true));
    assert_eq!(node.collect_selected_stream_indices(), vec![0, 1, 2]);

    let mut engine = ExtractorFilterEngine::new();
    engine.set_rule("audio", "Language", "RUS", true);

    let mut nodes = vec![node];
    engine.apply_to_tree(&mut nodes, ExtractionFlags::default(), Some("audio"));
    assert_eq!(nodes[0].collect_selected_stream_indices(), vec![0, 1]);
    assert_eq!(nodes[0].check_state, None);

    let jobs = build_extraction_jobs(&nodes, Path::new("/tmp/out"), ExtractionFlags::default());
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].selected_streams, Some(vec![0, 1]));
}

#[test]
fn conversion_plan_applies_per_category_options_and_suffixes() {
    let dir = TempDir::new().ok();
    assert!(dir.is_some());
    let Some(dir) = dir else {
        return;
    };

    let video_file = dir.path().join("clip.mkv");
    let audio_file = dir.path().join("song.wav");
    let image_file = dir.path().join("pic.jpg");
    let doc_file = dir.path().join("report.docx");
    for existing in [&video_file, &audio_file, &image_file, &doc_file] {
        assert!(fs::write(existing, b"stub").is_ok());
    }

    let mut options = ConversionOptions::from_settings(dir.path(), &AppSettings::default());
    options.video_format_index = 2; // MOV
    options.video_audio_copy_index = 1; // transcode
    options.video_audio_format_index = 1; // OPUS
    options.video_subtitle_mode_index = 1; // convert
    options.video_subtitle_format_index = 1; // ASS
    options.overwrite_video = true;
    options.suffix_video = "_v".to_string();

    options.audio_format_index = 0; // AAC
    options.audio_aac_encoder_index = 0; // FFmpeg
    options.overwrite_audio = false;
    options.suffix_audio = "_aud".to_string();

    options.photo_format_index = 0; // PNG
    options.png_compression_index = 2; // 9
    options.overwrite_image = true;
    options.suffix_image = "_img".to_string();

    options.document_format_index = 0; // PDF
    options.overwrite_document = false;
    options.suffix_document = "_doc".to_string();

    let plan = build_conversion_plan(&[video_file, audio_file, image_file, doc_file], &options);
    assert_eq!(plan.selected_video_format, "MOV");
    assert_eq!(plan.selected_audio_format, "AAC");
    assert_eq!(plan.selected_photo_format, "PNG");
    assert_eq!(plan.selected_document_format, "PDF");

    let video_settings = &plan.video_jobs[0].encoder_settings;
    assert_eq!(
        video_settings.get("audioMode").map(String::as_str),
        Some("transcode")
    );
    assert_eq!(
        video_settings.get("videoAudioFormat").map(String::as_str),
        Some("OPUS")
    );
    assert_eq!(
        video_settings.get("subtitleMode").map(String::as_str),
        Some("convert")
    );
    assert_eq!(
        video_settings.get("subtitleFormat").map(String::as_str),
        Some("ASS")
    );
    assert_eq!(
        video_settings.get("overwriteExisting").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        video_settings.get("outputSuffix").map(String::as_str),
        Some("_v")
    );

    let audio_settings = &plan.audio_jobs[0].encoder_settings;
    assert_eq!(
        audio_settings.get("aacEncoder").map(String::as_str),
        Some("ffmpeg")
    );
    assert_eq!(
        audio_settings.get("overwriteExisting").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        audio_settings.get("outputSuffix").map(String::as_str),
        Some("_aud")
    );

    let image_settings = &plan.image_jobs[0].encoder_settings;
    assert_eq!(
        image_settings.get("PngCompression").map(String::as_str),
        Some("9")
    );
    assert_eq!(
        image_settings.get("overwriteExisting").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        image_settings.get("outputSuffix").map(String::as_str),
        Some("_img")
    );

    let doc_settings = &plan.document_jobs[0].encoder_settings;
    assert_eq!(
        doc_settings.get("overwriteExisting").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        doc_settings.get("outputSuffix").map(String::as_str),
        Some("_doc")
    );
}

#[test]
fn conversion_plan_resolves_shared_and_per_category_concurrency_and_suffixes() {
    let dir = TempDir::new().ok();
    assert!(dir.is_some());
    let Some(dir) = dir else {
        return;
    };

    let video_file = dir.path().join("clip.mkv");
    let audio_file = dir.path().join("song.wav");
    let doc_file = dir.path().join("report.docx");
    let image_file = dir.path().join("pic.png");
    for file in [&video_file, &audio_file, &doc_file, &image_file] {
        assert!(fs::write(file, b"stub").is_ok());
    }

    // 1. Per-category concurrency and suffix settings
    let split_settings = AppSettings {
        converter_shared_concurrency_enabled: false,
        converter_concurrency_video: 3,
        converter_concurrency_audio: 6,
        converter_concurrency_document: 2,
        converter_concurrency_image: 8,
        converter_shared_suffix_enabled: false,
        use_suffix_video: true,
        suffix_video: "_vid".to_owned(),
        use_suffix_audio: false,
        ..AppSettings::default()
    };
    let split_opts = ConversionOptions::from_settings(dir.path(), &split_settings);
    let split_plan = build_conversion_plan(
        &[
            video_file.clone(),
            audio_file.clone(),
            doc_file.clone(),
            image_file.clone(),
        ],
        &split_opts,
    );
    assert_eq!(split_plan.max_concurrent_video, 3);
    assert_eq!(split_plan.max_concurrent_audio, 6);
    assert_eq!(split_plan.max_concurrent_document, 2);
    assert_eq!(split_plan.max_concurrent_image, 8);
    assert_eq!(
        split_plan.video_jobs[0]
            .encoder_settings
            .get("outputSuffix")
            .map(String::as_str),
        Some("_vid")
    );
    assert_eq!(
        split_plan.audio_jobs[0]
            .encoder_settings
            .get("overwriteExisting")
            .map(String::as_str),
        Some("true")
    );

    // 2. Global concurrency and suffix settings override per-category values
    let shared_settings = AppSettings {
        converter_shared_concurrency_enabled: true,
        converter_shared_concurrency: 4,
        converter_concurrency_video: 1,
        converter_shared_suffix_enabled: true,
        use_suffix_shared: true,
        suffix_shared: "_all".to_owned(),
        use_suffix_video: false,
        ..AppSettings::default()
    };
    let shared_opts = ConversionOptions::from_settings(dir.path(), &shared_settings);
    let shared_plan = build_conversion_plan(
        &[video_file, audio_file, doc_file, image_file],
        &shared_opts,
    );
    assert_eq!(shared_plan.max_concurrent_video, 4);
    assert_eq!(shared_plan.max_concurrent_audio, 4);
    assert_eq!(shared_plan.max_concurrent_document, 4);
    assert_eq!(shared_plan.max_concurrent_image, 4);
    for job in [
        &shared_plan.video_jobs[0],
        &shared_plan.audio_jobs[0],
        &shared_plan.document_jobs[0],
        &shared_plan.image_jobs[0],
    ] {
        assert_eq!(
            job.encoder_settings
                .get("overwriteExisting")
                .map(String::as_str),
            Some("false")
        );
        assert_eq!(
            job.encoder_settings.get("outputSuffix").map(String::as_str),
            Some("_all")
        );
    }
}

#[test]
fn downloader_groups_formats_and_prioritizes_russian_tracks() {
    let mut metadata = VideoMetadata {
        id: "test".to_string(),
        title: "Sample".to_string(),
        formats: vec![
            VideoFormat {
                format_id: "136".to_string(),
                extension: "mp4".to_string(),
                resolution: "1280x720".to_string(),
                file_size: "120MiB".to_string(),
                video_codec: "avc1".to_string(),
                audio_codec: "none".to_string(),
                note: "720p".to_string(),
                ..VideoFormat::default()
            },
            VideoFormat {
                format_id: "137".to_string(),
                extension: "mp4".to_string(),
                resolution: "1920x1080".to_string(),
                file_size: "250MiB".to_string(),
                video_codec: "avc1".to_string(),
                audio_codec: "none".to_string(),
                note: "1080p".to_string(),
                ..VideoFormat::default()
            },
            VideoFormat {
                format_id: "135".to_string(),
                extension: "mp4".to_string(),
                resolution: "854x480".to_string(),
                video_codec: "avc1".to_string(),
                audio_codec: "none".to_string(),
                note: "480p".to_string(),
                ..VideoFormat::default()
            },
            VideoFormat {
                format_id: "251-en".to_string(),
                extension: "webm".to_string(),
                video_codec: "none".to_string(),
                audio_codec: "opus".to_string(),
                language: "eng".to_string(),
                file_size: "15MiB".to_string(),
                ..VideoFormat::default()
            },
            VideoFormat {
                format_id: "140-ru".to_string(),
                extension: "m4a".to_string(),
                video_codec: "none".to_string(),
                audio_codec: "mp4a".to_string(),
                language: "rus".to_string(),
                note: "Dubbing".to_string(),
                file_size: "20MiB".to_string(),
                ..VideoFormat::default()
            },
        ],
        subtitles: vec![
            SubtitleFormat {
                language_code: "en".to_string(),
                name: "English".to_string(),
                ext: "vtt".to_string(),
                is_auto_generated: false,
            },
            SubtitleFormat {
                language_code: "ru".to_string(),
                name: "Russian".to_string(),
                ext: "srt".to_string(),
                is_auto_generated: false,
            },
        ],
        ..VideoMetadata::default()
    };

    let grouped = group_formats(&metadata);
    assert_eq!(grouped.video_groups.len(), 2);
    assert_eq!(grouped.video_groups[0].quality, "1080p");
    assert_eq!(grouped.audio_groups.len(), 2);
    assert_eq!(grouped.default_audio_index, Some(0));
    assert!(grouped.audio_groups[0].quality.contains("ru"));
    assert_eq!(grouped.subtitle_groups.len(), 2);
    assert_eq!(grouped.default_subtitle_index, Some(0));

    let total = estimate_total_size_mb(
        grouped.video_groups[0].selected_format(),
        grouped.audio_groups[0].selected_format(),
    );
    assert!((total - 270.0).abs() < 0.01);

    assert_eq!(normalize_language_code("rus"), "ru");
    assert_eq!(normalize_language_code("Japanese"), "ja");
    assert_eq!(
        format_download_progress(50.0, "~1.00GiB"),
        "0.50 GiB / ~1.00GiB"
    );

    let _ = BTreeMap::<String, String>::new();
    metadata.subtitles.clear();
    assert!(group_formats(&metadata).subtitle_groups.is_empty());
}

#[test]
fn conversion_plan_resolves_file_category_and_alongside_original_directories() {
    use melcora_lib::FileCategory;

    let dir = TempDir::new().ok();
    assert!(dir.is_some());
    let Some(dir) = dir else {
        return;
    };

    let dir_a = dir.path().join("src_a");
    let dir_b = dir.path().join("src_b");
    let global_out = dir.path().join("global_out");
    let cat_audio_out = dir.path().join("audio_out");
    let file_override_out = dir.path().join("custom_file_out");
    for d in [&dir_a, &dir_b] {
        assert!(fs::create_dir_all(d).is_ok());
    }

    let video_a = dir_a.join("clip.mkv");
    let audio_a = dir_a.join("track_a.wav");
    let audio_b = dir_b.join("track_b.flac");
    let image_b = dir_b.join("shot.png");
    for f in [&video_a, &audio_a, &audio_b, &image_b] {
        assert!(fs::write(f, b"stub").is_ok());
    }

    let mut options = ConversionOptions::from_settings(&global_out, &AppSettings::default());
    options.save_alongside_original = true;
    options
        .category_target_directories
        .insert(FileCategory::Audio, cat_audio_out.clone());
    options.file_target_directories.insert(
        audio_b.to_string_lossy().to_string(),
        file_override_out.clone(),
    );
    // Empty values must not override global rules
    options
        .category_target_directories
        .insert(FileCategory::Image, PathBuf::from("   "));

    let plan = build_conversion_plan(
        &[
            video_a.clone(),
            audio_a.clone(),
            audio_b.clone(),
            image_b.clone(),
        ],
        &options,
    );

    assert_eq!(plan.video_jobs.len(), 1);
    assert_eq!(plan.video_jobs[0].output_directory, dir_a);

    assert_eq!(plan.image_jobs.len(), 1);
    assert_eq!(plan.image_jobs[0].output_directory, dir_b);

    assert_eq!(plan.audio_jobs.len(), 2);
    assert_eq!(plan.audio_jobs[0].output_directory, cat_audio_out);
    assert_eq!(plan.audio_jobs[1].output_directory, file_override_out);

    // With save_alongside_original disabled, files without overrides go to global_out
    options.save_alongside_original = false;
    options.category_target_directories.clear();
    options.file_target_directories.clear();
    let fallback_plan = build_conversion_plan(&[video_a, audio_b], &options);
    assert_eq!(fallback_plan.video_jobs[0].output_directory, global_out);
    assert_eq!(fallback_plan.audio_jobs[0].output_directory, global_out);
}
