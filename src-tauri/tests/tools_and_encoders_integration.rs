//! Интеграционные тесты инфраструктурного слоя `melcora-infra`
//! на реальных фикстурах C# настроек, AES-256-GCM, FFmpeg/ffprobe, qaac, ImageMagick и yt-dlp.

use melcora_lib::downloader::manifest::{
    enrich_from_m3u8_content, enrich_from_mpd_xml, enrich_from_smooth_streaming_xml,
};
use melcora_lib::downloader::parser::{
    extract_meaningful_error as ytdlp_extract_error, is_valid_audio_format, parse_metadata,
    split_arguments, try_parse_progress,
};
use melcora_lib::encoders::imagemagick::parse_magick_progress;
use melcora_lib::encoders::qaac::parse_qaac_progress;
use melcora_lib::ffmpeg::parser::{
    extract_meaningful_error as ffmpeg_extract_error, parse_progress, parse_streams_csv,
    parse_streams_json, resolve_extension,
};
use melcora_lib::process::buffer::{OutputBuffer, redact_arguments};
use melcora_lib::process::encoding::decode_output;
use melcora_lib::{
    AppPaths, AuthPreset, ConversionJob, LogLevel, MelcoraError, OutputEncoding, ProcessRequest,
    ProcessRunner, ToolLocator, VideoFormat, VideoMetadata,
};
use melcora_lib::{
    FfmpegAudioEncoder, FileLogService, ImageMagickEncoder, PortablePaths, PortableToolLocator,
    QaacEncoder, SystemProcessRunner, app_version, auth::crypto, exe_file_name,
    parse_ffprobe_report, write_atomic, write_netrc,
};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AuthFileFixture {
    auth_presets: Vec<AuthPreset>,
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
}

#[test]
fn infra_banner_contains_version() {
    assert!(app_version().contains("0.0.1"));
}

#[test]
fn portable_paths_writes_atomically_and_creates_temp_dir() {
    let Ok(temp_root) = TempDir::new() else {
        return;
    };

    let paths = PortablePaths::from_base_dir(temp_root.path());
    assert!(paths.data_directory().is_dir());
    assert!(paths.temp_directory().is_dir());

    let target = paths.data_directory().join("nested").join("test.json");
    assert!(write_atomic(&target, br#"{"ok":true}"#).is_ok());
    assert_eq!(
        fs::read_to_string(&target).ok().as_deref(),
        Some(r#"{"ok":true}"#)
    );
}

#[test]
fn tool_locator_discovers_tools_upward_and_prioritizes_a_ffmpeg() {
    let Ok(temp_root) = TempDir::new() else {
        return;
    };
    let tools_ffmpeg = temp_root.path().join("tools").join("ffmpeg");
    assert!(fs::create_dir_all(&tools_ffmpeg).is_ok());

    let std_ffmpeg = tools_ffmpeg.join(exe_file_name("ffmpeg"));
    let a_ffmpeg = tools_ffmpeg.join(exe_file_name("a-ffmpeg"));
    assert!(fs::write(&std_ffmpeg, b"").is_ok());
    assert!(fs::write(&a_ffmpeg, b"").is_ok());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&std_ffmpeg, fs::Permissions::from_mode(0o755));
        let _ = fs::set_permissions(&a_ffmpeg, fs::Permissions::from_mode(0o755));
    }

    let nested_bin_dir = temp_root.path().join("target").join("debug");
    assert!(fs::create_dir_all(&nested_bin_dir).is_ok());

    let locator = PortableToolLocator::from_base_dir(&nested_bin_dir);
    let resolved = locator.ffmpeg_path();
    assert!(resolved.is_ok());
    if let Ok(path) = resolved {
        assert_eq!(path.file_name(), a_ffmpeg.file_name());
    }
}

#[test]
fn crypto_decrypts_real_csharp_v2_fixture_and_roundtrips() {
    let dir = fixtures_dir();
    let auth_json_path = dir.join("auth_presets_sample.json");
    let key_path = dir.join("auth_data_key.txt");

    let json_text = fs::read_to_string(&auth_json_path).ok();
    assert!(json_text.is_some());
    let parsed: Option<AuthFileFixture> = json_text.and_then(|txt| serde_json::from_str(&txt).ok());
    assert!(parsed.is_some());

    if let Some(data) = parsed {
        assert_eq!(data.auth_presets.len(), 3);
        assert_eq!(
            crypto::decrypt(&data.auth_presets[0].password, &key_path)
                .ok()
                .as_deref(),
            Some("S3cr3t!Пароль#2026")
        );
        assert_eq!(
            crypto::decrypt(&data.auth_presets[1].password, &key_path)
                .ok()
                .as_deref(),
            Some("ascii_pass_123")
        );
        assert_eq!(
            crypto::decrypt(&data.auth_presets[2].password, &key_path)
                .ok()
                .as_deref(),
            Some("")
        );
    }

    let Ok(tmp) = TempDir::new() else {
        return;
    };
    let local_key = tmp.path().join("auth_data.key");
    let encrypted = crypto::encrypt("Тест_Пароль!123", &local_key);
    assert!(encrypted.is_ok());
    if let Ok(blob) = encrypted {
        assert!(crypto::is_encrypted_blob(&blob));
        let decrypted = crypto::decrypt(&blob, &local_key);
        assert_eq!(decrypted.ok().as_deref(), Some("Тест_Пароль!123"));
    }
}

#[test]
fn write_netrc_writes_expected_format() {
    let Ok(tmp) = TempDir::new() else {
        return;
    };
    let paths = PortablePaths::from_base_dir(tmp.path());

    let written = write_netrc(
        paths.data_directory(),
        "https://boosty.to/channel",
        "user1",
        "pass1",
    );
    assert!(written.is_ok());
    if let Ok(file_path) = written {
        let content = fs::read_to_string(file_path).ok();
        assert_eq!(
            content.as_deref(),
            Some("machine boosty.to login user1 password pass1\n")
        );
    }
}

#[test]
fn redact_arguments_masks_secrets_and_url_query() {
    let args = vec![
        "--password".to_owned(),
        "my_secret".to_owned(),
        "https://cdn.example.com/video/seg.mp4?token=abc&exp=123".to_owned(),
    ];
    let redacted = redact_arguments(&args);
    assert!(!redacted.contains("my_secret"));
    assert!(!redacted.contains("token=abc"));
    assert!(redacted.contains("--password ***"));
    assert!(redacted.contains("https://cdn.example.com/video/seg.mp4"));
}

#[test]
fn decode_output_decodes_cp1251_cyrillic() {
    let bytes = [0xCF_u8, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2];
    let decoded = decode_output(&bytes, OutputEncoding::Windows1251);
    assert_eq!(decoded, "Привет");
}

#[test]
fn output_buffer_truncates_and_keeps_tail() {
    let mut buf = OutputBuffer::new(true);
    let chunk = "A".repeat(4096);
    for _ in 0..80 {
        buf.push_line(&chunk);
    }
    buf.push_line("FINAL_ERROR_LINE");
    assert!(buf.is_truncated());
    let text = buf.finish();
    assert!(text.contains("FINAL_ERROR_LINE"));
}

#[test]
fn file_log_service_writes_to_disk_and_notifies_subscribers() {
    let Ok(tmp) = TempDir::new() else {
        return;
    };
    let logs_dir = tmp.path().join("logs");
    let received = Arc::new(Mutex::new(Vec::<String>::new()));
    let received_clone = Arc::clone(&received);

    {
        let service = FileLogService::new(&logs_dir);
        service.subscribe(Arc::new(move |entry| {
            if let Ok(mut guard) = received_clone.lock() {
                guard.push(format!("[{}] {}", entry.level, entry.message));
            }
        }));
        service.log_message(LogLevel::Information, "Тестовое событие", "");
        service.log_message_with_source(LogLevel::Warning, "Converter", "Событие конвертера", "");
    }

    let log_content = fs::read_to_string(logs_dir.join("app.log")).ok();
    assert!(
        log_content
            .as_deref()
            .is_some_and(|txt| txt.contains("[INF] [System] Тестовое событие"))
    );
    assert!(
        log_content
            .as_deref()
            .is_some_and(|txt| txt.contains("[WRN] [Converter] Событие конвертера"))
    );

    let sub_count = received.lock().map(|g| g.len()).unwrap_or(0);
    assert_eq!(sub_count, 2);
}

#[test]
fn ffmpeg_parsers_handle_fixtures_and_extensions() {
    let progress_txt = fs::read_to_string(fixtures_dir().join("ffmpeg_progress.txt")).ok();
    assert!(progress_txt.is_some());
    if let Some(txt) = progress_txt {
        let lines: Vec<&str> = txt.lines().collect();
        let p1 = parse_progress(lines[0], Duration::from_secs(100));
        assert_eq!(p1, Some(5.0));
        let p3 = parse_progress(lines[2], Duration::from_secs(100));
        assert!(p3.is_some_and(|v| (v - 83.45).abs() < 0.01));
        assert_eq!(parse_progress(lines[3], Duration::from_secs(100)), None);
    }

    let error_txt = fs::read_to_string(fixtures_dir().join("ffmpeg_error.txt")).ok();
    if let Some(err) = error_txt {
        let meaningful = ffmpeg_extract_error(&err);
        assert!(meaningful.contains("Conversion failed!"));
        assert!(!meaningful.contains("frame="));
        assert!(!meaningful.contains("Press [q]"));
    }

    let csv = "0,h264,video\n1,aac,audio\n2,ass,subtitle\n3,ttf,attachment\n";
    let descriptors = parse_streams_csv(csv);
    assert_eq!(descriptors.len(), 4);
    assert_eq!(resolve_extension(&descriptors[0], false), "h264");
    assert_eq!(resolve_extension(&descriptors[0], true), "mp4");
    assert_eq!(resolve_extension(&descriptors[1], false), "m4a");
    assert_eq!(resolve_extension(&descriptors[2], false), "mks");
    assert_eq!(resolve_extension(&descriptors[3], false), "ttf");
}

#[test]
fn ffprobe_report_parses_fixture_and_detects_hdr() {
    let json = fs::read_to_string(fixtures_dir().join("ffprobe_streams.json")).ok();
    assert!(json.is_some());
    if let Some(content) = json {
        let streams = parse_streams_json(&content);
        assert_eq!(streams.len(), 5);
        assert_eq!(streams[1].language, "rus");
        assert_eq!(streams[4].filename, "DejaVuSans.ttf");

        let details = parse_ffprobe_report(
            Path::new("D:/Media/sample_movie.mkv"),
            1_500_000_000,
            &content,
        );
        assert!(details.is_ok());
        if let Ok(report) = details {
            assert_eq!(report.video_streams.len(), 1);
            assert_eq!(report.video_streams[0].dynamic_range, "HDR10");
            assert_eq!(report.video_streams[0].resolution, "1920x1080");
            assert_eq!(report.audio_streams.len(), 2);
            assert_eq!(report.audio_streams[0].channels_formatted, "5.1 (Объёмный)");
            assert_eq!(report.subtitle_streams.len(), 1);
            assert!(report.formatted_text_report.contains("MediaInfo отчёт"));
        }
    }
}

#[test]
fn qaac_and_magick_progress_parsers_match_fixtures() {
    if let Ok(qaac_txt) = fs::read_to_string(fixtures_dir().join("qaac_progress.txt")) {
        let pcts: Vec<f64> = qaac_txt.lines().filter_map(parse_qaac_progress).collect();
        assert_eq!(pcts, vec![12.3, 50.0, 100.0]);
    }

    if let Ok(magick_txt) = fs::read_to_string(fixtures_dir().join("magick_progress.txt")) {
        let pcts: Vec<f64> = magick_txt
            .lines()
            .filter_map(parse_magick_progress)
            .collect();
        assert_eq!(pcts, vec![0.0, 45.0, 100.0]);
    }
}

#[test]
fn encoder_argument_builders_avoid_double_dash_and_validate_settings() {
    let mut audio_settings = BTreeMap::new();
    audio_settings.insert("bitrate".to_owned(), "320k".to_owned());
    let mp3_job = ConversionJob::create("D:/in.wav", "D:/out", "MP3", Some(audio_settings));
    let mp3_args = FfmpegAudioEncoder::build_arguments(&mp3_job, Path::new("D:/out/in.mp3"));
    assert!(mp3_args.windows(2).any(|w| w == ["-b:a", "320k"]));
    assert!(mp3_args.contains(&"-stats".to_owned()));
    assert!(!mp3_args.contains(&"--".to_owned()));

    let mut video_aac_settings = BTreeMap::new();
    video_aac_settings.insert("audioMode".to_owned(), "aac".to_owned());
    let video_aac_job =
        ConversionJob::create("D:/clip.mkv", "D:/out", "MP4", Some(video_aac_settings));
    let video_aac_args = melcora_lib::FfmpegVideoEncoder::build_arguments(
        &video_aac_job,
        Path::new("D:/out/clip.mp4"),
    );
    assert!(video_aac_args.contains(&"-stats".to_owned()));
    assert!(video_aac_args.windows(2).any(|w| w == ["-c:a", "aac"]));
    assert!(!video_aac_args.contains(&"-an".to_owned()));

    let webm_job = ConversionJob::create("D:/clip.mp4", "D:/out", "WEBM", None);
    let webm_args =
        melcora_lib::FfmpegVideoEncoder::build_arguments(&webm_job, Path::new("D:/out/clip.webm"));
    assert!(webm_args.windows(2).any(|w| w == ["-c:v", "libvpx-vp9"]));
    assert!(webm_args.windows(2).any(|w| w == ["-c:a", "libopus"]));

    let mut img_settings = BTreeMap::new();
    img_settings.insert("PhotoQuality".to_owned(), "85".to_owned());
    img_settings.insert("IsWebpLossless".to_owned(), "true".to_owned());
    let webp_job = ConversionJob::create("D:/pic.png", "D:/out", "WEBP", Some(img_settings));
    let webp_args = ImageMagickEncoder::build_arguments(&webp_job, Path::new("D:/out/pic.webp"));
    assert!(webp_args.windows(2).any(|w| w == ["-quality", "85"]));
    assert!(
        webp_args
            .windows(2)
            .any(|w| w == ["-define", "webp:lossless=true"])
    );

    let mut qaac_settings = BTreeMap::new();
    qaac_settings.insert("quality".to_owned(), "VBR 109".to_owned());
    let qaac_job = ConversionJob::create("D:/in.wav", "D:/out", "QAAC", Some(qaac_settings));
    let qaac_args = QaacEncoder::build_arguments(&qaac_job, Path::new("D:/out/in.m4a"), false);
    assert!(qaac_args.windows(2).any(|w| w == ["--tvbr", "109"]));
    assert!(!qaac_args.contains(&"--".to_owned()));
}

#[test]
fn encoder_arguments_cover_new_video_subtitles_audio_caps_and_photo_settings() {
    let dir = TempDir::new().ok();
    assert!(dir.is_some());
    let Some(dir) = dir else {
        return;
    };

    // Видео MOV: перекодирование аудио в OPUS и конвертация субтитров в mov_text
    let mut mov_settings = BTreeMap::new();
    mov_settings.insert("audioMode".to_owned(), "transcode".to_owned());
    mov_settings.insert("videoAudioFormat".to_owned(), "OPUS".to_owned());
    mov_settings.insert("subtitleMode".to_owned(), "convert".to_owned());
    mov_settings.insert("subtitleFormat".to_owned(), "SRT".to_owned());
    let mov_job = ConversionJob::create("D:/clip.mkv", "D:/out", "MOV", Some(mov_settings));
    let mov_args =
        melcora_lib::FfmpegVideoEncoder::build_arguments(&mov_job, Path::new("D:/out/clip.mov"));
    assert!(mov_args.windows(2).any(|w| w == ["-c:a", "libopus"]));
    assert!(mov_args.windows(2).any(|w| w == ["-c:s", "mov_text"]));
    assert!(
        mov_args
            .windows(2)
            .any(|w| w == ["-movflags", "+faststart"])
    );

    // Видео MKV: конвертация субтитров в ASS при копировании аудио
    let mut mkv_settings = BTreeMap::new();
    mkv_settings.insert("audioMode".to_owned(), "copy".to_owned());
    mkv_settings.insert("subtitleMode".to_owned(), "convert".to_owned());
    mkv_settings.insert("subtitleFormat".to_owned(), "ASS".to_owned());
    let mkv_job = ConversionJob::create("D:/clip.mp4", "D:/out", "MKV", Some(mkv_settings));
    let mkv_args =
        melcora_lib::FfmpegVideoEncoder::build_arguments(&mkv_job, Path::new("D:/out/clip.mkv"));
    assert!(mkv_args.windows(2).any(|w| w == ["-c:a", "copy"]));
    assert!(mkv_args.windows(2).any(|w| w == ["-c:s", "ass"]));

    // Видео M4V: удаление субтитров
    let mut m4v_settings = BTreeMap::new();
    m4v_settings.insert("subtitleMode".to_owned(), "strip".to_owned());
    let m4v_job = ConversionJob::create("D:/clip.mkv", "D:/out", "M4V", Some(m4v_settings));
    let m4v_args =
        melcora_lib::FfmpegVideoEncoder::build_arguments(&m4v_job, Path::new("D:/out/clip.m4v"));
    assert!(m4v_args.contains(&"-sn".to_owned()));

    // Видео TS: копирование субтитров
    let mut ts_settings = BTreeMap::new();
    ts_settings.insert("subtitleMode".to_owned(), "copy".to_owned());
    let ts_job = ConversionJob::create("D:/clip.mkv", "D:/out", "TS", Some(ts_settings));
    let ts_args =
        melcora_lib::FfmpegVideoEncoder::build_arguments(&ts_job, Path::new("D:/out/clip.ts"));
    assert!(ts_args.windows(2).any(|w| w == ["-c:s", "copy"]));

    // Аудио OPUS: битрейт 448k ограничивается потолком 320k
    let mut opus_settings = BTreeMap::new();
    opus_settings.insert("bitrate".to_owned(), "448k".to_owned());
    let opus_job = ConversionJob::create("D:/song.wav", "D:/out", "OPUS", Some(opus_settings));
    let opus_args = FfmpegAudioEncoder::build_arguments(&opus_job, Path::new("D:/out/song.opus"));
    assert!(opus_args.windows(2).any(|w| w == ["-b:a", "320k"]));

    // Фото PNG: уровень сжатия без -quality
    let mut png_settings = BTreeMap::new();
    png_settings.insert("PngCompression".to_owned(), "9".to_owned());
    png_settings.insert("PhotoQuality".to_owned(), "90".to_owned());
    let png_job = ConversionJob::create("D:/pic.jpg", "D:/out", "PNG", Some(png_settings));
    let png_args = ImageMagickEncoder::build_arguments(&png_job, Path::new("D:/out/pic.png"));
    assert!(
        png_args
            .windows(2)
            .any(|w| w == ["-define", "png:compression-level=9"])
    );
    assert!(!png_args.contains(&"-quality".to_owned()));

    // Фото BMP: без -quality
    let mut bmp_settings = BTreeMap::new();
    bmp_settings.insert("PhotoQuality".to_owned(), "90".to_owned());
    let bmp_job = ConversionJob::create("D:/pic.png", "D:/out", "BMP", Some(bmp_settings));
    let bmp_args = ImageMagickEncoder::build_arguments(&bmp_job, Path::new("D:/out/pic.bmp"));
    assert!(!bmp_args.contains(&"-quality".to_owned()));

    // Имя выходного файла с суффиксом и анти-перезаписью
    let input_path = dir.path().join("photo.jpg");
    let first_out = melcora_lib::portable::build_output_path_with_suffix(
        dir.path(),
        &input_path,
        ".png",
        "_web",
        false,
    );
    assert!(first_out.ends_with("photo_web.png"));
    assert!(fs::write(&first_out, b"stub").is_ok());

    let second_out = melcora_lib::portable::build_output_path_with_suffix(
        dir.path(),
        &input_path,
        ".png",
        "_web",
        false,
    );
    assert!(second_out.ends_with("photo_web_1.png"));
}

#[test]
fn ytdlp_parsers_and_manifest_enrichers_handle_fixtures() {
    assert!(is_valid_audio_format(Some("MP3")));
    assert!(!is_valid_audio_format(Some("exe")));
    assert_eq!(
        split_arguments(Some(r#"--cookies "C:\My Path\cookies.txt" --no-mtime"#)),
        vec!["--cookies", r"C:\My Path\cookies.txt", "--no-mtime"]
    );

    if let Ok(progress_txt) = fs::read_to_string(fixtures_dir().join("ytdlp_progress.txt")) {
        let parsed: Vec<_> = progress_txt
            .lines()
            .filter_map(try_parse_progress)
            .collect();
        assert_eq!(parsed.len(), 3);
        assert!((parsed[0].percent - 4.2).abs() < 0.01);
        assert_eq!(parsed[1].eta, "00:02");

        let err = ytdlp_extract_error(&progress_txt);
        assert!(err.contains("Private video"));
        assert!(!err.contains("[download]"));
    }

    if let Ok(info_json) = fs::read_to_string(fixtures_dir().join("ytdlp_info.json")) {
        let meta = parse_metadata(&info_json);
        assert!(meta.is_ok());
        if let Ok(m) = meta {
            assert_eq!(m.id, "abc123XYZ");
            assert_eq!(m.duration, "3:05");
            assert_eq!(m.formats.len(), 4);
            assert_eq!(m.subtitles.len(), 3);
        }
    }

    let base_meta = VideoMetadata {
        id: "1".to_owned(),
        title: "manifest".to_owned(),
        channel: "Unknown".to_owned(),
        formats: vec![
            VideoFormat {
                format_id: "v1080".to_owned(),
                file_size: "Unknown".to_owned(),
                ..Default::default()
            },
            VideoFormat {
                format_id: "a128".to_owned(),
                file_size: "Unknown".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    if let Ok(mpd_xml) = fs::read_to_string(fixtures_dir().join("manifest_dash.mpd")) {
        let enriched = enrich_from_mpd_xml(
            "https://cdn.example.com/stream.mpd",
            &mpd_xml,
            base_meta.clone(),
        );
        assert_eq!(enriched.title, "DASH Видеопоток");
        assert_eq!(enriched.channel, "cdn.example.com");
        assert_eq!(enriched.duration, "2:31");
        assert_eq!(enriched.formats[0].fps, "60fps");
        assert_eq!(enriched.formats[1].language, "ru");
        assert_eq!(enriched.formats[1].note, "Русская дорожка");
        assert!(enriched.formats[0].file_size.starts_with('~'));
    }

    if let Ok(m3u8_txt) = fs::read_to_string(fixtures_dir().join("manifest_hls.m3u8")) {
        let enriched = enrich_from_m3u8_content(
            "https://hls.example.com/live/index.m3u8",
            &m3u8_txt,
            base_meta.clone(),
        );
        assert_eq!(enriched.title, "HLS Видеопоток");
        assert_eq!(enriched.duration, "0:16");
    }

    if let Ok(ism_xml) = fs::read_to_string(fixtures_dir().join("manifest_smooth.ism")) {
        let enriched = enrich_from_smooth_streaming_xml(
            "https://smooth.example.com/video.ism/Manifest",
            &ism_xml,
            base_meta,
        );
        assert_eq!(enriched.title, "Smooth Streaming Видеопоток");
        assert_eq!(enriched.duration, "2:31");
    }
}

#[tokio::test]
async fn process_runner_captures_output_cancels_and_times_out() {
    let runner = SystemProcessRunner::new();
    let token = CancellationToken::new();

    #[cfg(target_os = "windows")]
    let (exe, ok_args, slow_args) = (
        PathBuf::from("cmd.exe"),
        vec![
            "/C".to_owned(),
            "echo".to_owned(),
            "hello_melcora".to_owned(),
        ],
        vec![
            "/C".to_owned(),
            "powershell".to_owned(),
            "-NoProfile".to_owned(),
            "-Command".to_owned(),
            "Start-Sleep -Seconds 10".to_owned(),
        ],
    );

    #[cfg(not(target_os = "windows"))]
    let (exe, ok_args, slow_args) = (
        PathBuf::from("sh"),
        vec!["-c".to_owned(), "echo hello_melcora".to_owned()],
        vec!["-c".to_owned(), "sleep 10".to_owned()],
    );

    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let lines_ref = Arc::clone(&lines);

    let result = runner
        .run(
            ProcessRequest::new(&exe, ok_args),
            token.clone(),
            Some(Arc::new(move |line| {
                if let Ok(mut guard) = lines_ref.lock() {
                    guard.push(line.to_owned());
                }
            })),
        )
        .await;

    assert!(result.is_ok());
    if let Ok(res) = result {
        assert!(res.is_success());
        assert!(res.standard_output.contains("hello_melcora"));
    }

    let cancel_token = CancellationToken::new();
    let trigger = cancel_token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(250)).await;
        trigger.cancel();
    });

    let cancelled = runner
        .run(
            ProcessRequest::new(&exe, slow_args.clone()),
            cancel_token,
            None,
        )
        .await;
    assert!(matches!(cancelled, Err(MelcoraError::Cancelled)));

    let mut timeout_req = ProcessRequest::new(&exe, slow_args);
    timeout_req.timeout = Some(Duration::from_millis(200));
    let timed_out = runner
        .run(timeout_req, CancellationToken::new(), None)
        .await;
    assert!(matches!(timed_out, Err(MelcoraError::Timeout { .. })));
}

#[tokio::test]
async fn pause_controller_suspends_resumes_and_respects_cancellation() {
    use melcora_lib::{PauseController, with_pause_controller};

    let pause = PauseController::new();
    let token = CancellationToken::new();

    // 1. Пауза до старта задачи должна немедленно прерываться при отмене
    assert!(pause.pause());
    let wait_ctrl = Arc::clone(&pause);
    let wait_token = token.clone();
    let cancel_trigger = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(80)).await;
        cancel_trigger.cancel();
    });
    let wait_res = wait_ctrl.wait_if_paused(&wait_token).await;
    assert!(matches!(wait_res, Err(MelcoraError::Cancelled)));
    assert!(pause.resume());

    // 2. Мгновенная заморозка и возобновление запущенного дочернего процесса
    let runner = SystemProcessRunner::new();
    #[cfg(target_os = "windows")]
    let (exe, args) = (
        PathBuf::from("cmd.exe"),
        vec![
            "/C".to_owned(),
            "powershell".to_owned(),
            "-NoProfile".to_owned(),
            "-Command".to_owned(),
            "Start-Sleep -Milliseconds 350; Write-Output resumed_ok".to_owned(),
        ],
    );
    #[cfg(not(target_os = "windows"))]
    let (exe, args) = (
        PathBuf::from("sh"),
        vec!["-c".to_owned(), "sleep 0.35; echo resumed_ok".to_owned()],
    );

    let ctrl_for_task = Arc::clone(&pause);
    let handle = tokio::spawn(async move {
        with_pause_controller(
            ctrl_for_task,
            runner.run(
                ProcessRequest::new(&exe, args),
                CancellationToken::new(),
                None,
            ),
        )
        .await
    });

    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(pause.pause());
    tokio::time::sleep(Duration::from_millis(220)).await;
    assert!(
        !handle.is_finished(),
        "процесс не должен завершиться во время паузы"
    );

    assert!(pause.resume());
    let joined = handle.await;
    assert!(joined.is_ok());
    if let Ok(run_res) = joined {
        assert!(run_res.is_ok());
        if let Ok(out) = run_res {
            assert!(out.is_success());
            assert!(out.standard_output.contains("resumed_ok"));
        }
    }
}

#[test]
fn downloader_browser_mapping_and_quoted_arguments_preserve_cross_platform_values() {
    use melcora_lib::resolve_browser_name;

    assert_eq!(resolve_browser_name(0), "chrome");
    #[cfg(target_os = "macos")]
    assert_eq!(resolve_browser_name(4), "safari");
    #[cfg(not(target_os = "macos"))]
    assert_eq!(resolve_browser_name(4), "chrome");
    assert_eq!(resolve_browser_name(5), "vivaldi");
    assert_eq!(resolve_browser_name(6), "brave");
    assert_eq!(resolve_browser_name(99), "chrome");

    let parsed = split_arguments(Some(
        "--netrc-location '/home/user/my data/netrc' --cookies-from-browser \"safari\" --postprocessor-args \"ThumbnailsConvertor:-q:v 1\"",
    ));
    assert_eq!(
        parsed,
        vec![
            "--netrc-location",
            "/home/user/my data/netrc",
            "--cookies-from-browser",
            "safari",
            "--postprocessor-args",
            "ThumbnailsConvertor:-q:v 1",
        ]
    );
}

#[test]
fn converter_cross_platform_edge_cases_in_encoders() {
    use melcora_lib::FfmpegVideoEncoder;
    use melcora_lib::encoders::imagemagick::parse_heic_write_support;

    // 1. AVI с H.264 добавляет Annex B bitstream filter и переводит Opus в MP3
    let mut avi_settings = BTreeMap::new();
    avi_settings.insert("audioMode".to_owned(), "transcode".to_owned());
    avi_settings.insert("videoAudioFormat".to_owned(), "OPUS".to_owned());
    let avi_job = ConversionJob::create("D:/clip.mkv", "D:/out", "AVI", Some(avi_settings));
    let avi_args = FfmpegVideoEncoder::build_arguments_with_codec(
        &avi_job,
        Path::new("D:/out/clip.avi"),
        Some("h264"),
    );
    assert!(
        avi_args
            .windows(2)
            .any(|w| w == ["-bsf:v", "h264_mp4toannexb"])
    );
    assert!(avi_args.windows(2).any(|w| w == ["-c:a", "libmp3lame"]));

    // 2. MKV copy не использует -map 0 (не захватывает tmcd/data), а mov_text заменяет на srt
    let mut mkv_copy_settings = BTreeMap::new();
    mkv_copy_settings.insert("subtitleMode".to_owned(), "copy".to_owned());
    let mkv_copy_job =
        ConversionJob::create("D:/cam.mov", "D:/out", "MKV", Some(mkv_copy_settings));
    let mkv_copy_args =
        FfmpegVideoEncoder::build_arguments(&mkv_copy_job, Path::new("D:/out/cam.mkv"));
    assert!(!mkv_copy_args.windows(2).any(|w| w == ["-map", "0"]));
    assert!(mkv_copy_args.windows(2).any(|w| w == ["-map", "0:v?"]));
    assert!(mkv_copy_args.windows(2).any(|w| w == ["-map", "0:t?"]));

    let mut mkv_movtext_settings = BTreeMap::new();
    mkv_movtext_settings.insert("subtitleMode".to_owned(), "convert".to_owned());
    mkv_movtext_settings.insert("subtitleFormat".to_owned(), "MOV_TEXT".to_owned());
    let mkv_movtext_job =
        ConversionJob::create("D:/clip.mp4", "D:/out", "MKV", Some(mkv_movtext_settings));
    let mkv_movtext_args =
        FfmpegVideoEncoder::build_arguments(&mkv_movtext_job, Path::new("D:/out/clip.mkv"));
    assert!(mkv_movtext_args.windows(2).any(|w| w == ["-c:s", "srt"]));

    // 3. QAAC / ALAC определяют необходимость декодирования входного формата во временный WAV
    assert!(!QaacEncoder::needs_wav_predecode(
        Path::new("song.wav"),
        false
    ));
    assert!(!QaacEncoder::needs_wav_predecode(
        Path::new("song.MP3"),
        false
    ));
    assert!(QaacEncoder::needs_wav_predecode(
        Path::new("song.flac"),
        false
    ));
    assert!(QaacEncoder::needs_wav_predecode(
        Path::new("song.opus"),
        false
    ));
    assert!(!QaacEncoder::needs_wav_predecode(
        Path::new("song.wav"),
        true
    ));
    assert!(QaacEncoder::needs_wav_predecode(
        Path::new("song.mp3"),
        true
    ));
    assert!(QaacEncoder::needs_wav_predecode(
        Path::new("song.flac"),
        true
    ));

    // 4. Проверка поддержки записи HEIC в выводе `magick -list format`
    let windows_list =
        "     AVIF  rw+   AV1 Image File Format\n     HEIC  r--   High Efficiency Image Format\n";
    assert!(!parse_heic_write_support(windows_list));
    let macos_list = "     HEIC* rw+   High Efficiency Image Format\n";
    assert!(parse_heic_write_support(macos_list));
}

#[tokio::test]
async fn converter_end_to_end_pipeline_with_portable_tools() {
    use melcora_lib::{
        AppSettings, ConversionOptions, ConversionOrchestrator, TaskbarProgress,
        TaskbarProgressState, build_conversion_plan,
    };

    struct DummyTaskbar;
    impl TaskbarProgress for DummyTaskbar {
        fn set_progress_state(&self, _state: TaskbarProgressState) {}
        fn set_progress_value(&self, _completed: u64, _total: u64) {}
        fn set_progress_percent(&self, _percent: f64) {}
        fn reset(&self) {}
    }

    let portable_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("Portable-Melcora");
    if !portable_dir.join("tools").is_dir() {
        return;
    }

    let Ok(tmp) = TempDir::new() else {
        return;
    };
    let src_dir = tmp.path().join("src");
    let out_dir = tmp.path().join("out");
    assert!(fs::create_dir_all(&src_dir).is_ok());
    assert!(fs::create_dir_all(&out_dir).is_ok());

    let locator = Arc::new(PortableToolLocator::from_base_dir(&portable_dir));
    let runner = Arc::new(SystemProcessRunner::new());
    let Ok(ffmpeg) = locator.ffmpeg_path() else {
        return;
    };
    let Ok(magick) = locator.image_magick_path() else {
        return;
    };

    let wav_in = src_dir.join("tone.wav");
    let flac_in = src_dir.join("tone.flac");
    let mp3_in = src_dir.join("tone.mp3");
    let mkv_in = src_dir.join("clip.mkv");
    let png_in = src_dir.join("pic.png");

    let token = CancellationToken::new();
    let gen_wav = runner
        .run(
            ProcessRequest::new(
                &ffmpeg,
                vec![
                    "-nostdin".into(),
                    "-hide_banner".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-y".into(),
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    "sine=frequency=440:duration=1".into(),
                    wav_in.to_string_lossy().into_owned(),
                ],
            ),
            token.clone(),
            None,
        )
        .await;
    assert!(gen_wav.is_ok_and(|o| o.is_success()));

    let gen_flac = runner
        .run(
            ProcessRequest::new(
                &ffmpeg,
                vec![
                    "-nostdin".into(),
                    "-hide_banner".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-y".into(),
                    "-i".into(),
                    wav_in.to_string_lossy().into_owned(),
                    "-c:a".into(),
                    "flac".into(),
                    flac_in.to_string_lossy().into_owned(),
                ],
            ),
            token.clone(),
            None,
        )
        .await;
    assert!(gen_flac.is_ok_and(|o| o.is_success()));

    let gen_mp3 = runner
        .run(
            ProcessRequest::new(
                &ffmpeg,
                vec![
                    "-nostdin".into(),
                    "-hide_banner".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-y".into(),
                    "-i".into(),
                    wav_in.to_string_lossy().into_owned(),
                    "-c:a".into(),
                    "libmp3lame".into(),
                    "-b:a".into(),
                    "192k".into(),
                    mp3_in.to_string_lossy().into_owned(),
                ],
            ),
            token.clone(),
            None,
        )
        .await;
    assert!(gen_mp3.is_ok_and(|o| o.is_success()));

    let gen_mkv = runner
        .run(
            ProcessRequest::new(
                &ffmpeg,
                vec![
                    "-nostdin".into(),
                    "-hide_banner".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-y".into(),
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    "color=c=blue:s=160x120:d=1".into(),
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    "sine=frequency=440:duration=1".into(),
                    "-c:v".into(),
                    "libx264".into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                    "-c:a".into(),
                    "aac".into(),
                    mkv_in.to_string_lossy().into_owned(),
                ],
            ),
            token.clone(),
            None,
        )
        .await;
    assert!(gen_mkv.is_ok_and(|o| o.is_success()));

    let gen_png = runner
        .run(
            ProcessRequest::new(
                &magick,
                vec![
                    "-size".into(),
                    "64x64".into(),
                    "xc:coral".into(),
                    png_in.to_string_lossy().into_owned(),
                ],
            ),
            token.clone(),
            None,
        )
        .await;
    assert!(gen_png.is_ok_and(|o| o.is_success()));

    let encoders: Vec<Arc<dyn melcora_lib::MediaEncoder>> = vec![
        Arc::new(melcora_lib::FfmpegVideoEncoder::new(
            Arc::clone(&locator) as Arc<dyn ToolLocator>,
            Arc::clone(&runner) as Arc<dyn ProcessRunner>,
        )),
        Arc::new(QaacEncoder::new(
            Arc::clone(&locator) as Arc<dyn ToolLocator>,
            Arc::clone(&runner) as Arc<dyn ProcessRunner>,
        )),
        Arc::new(FfmpegAudioEncoder::new(
            Arc::clone(&locator) as Arc<dyn ToolLocator>,
            Arc::clone(&runner) as Arc<dyn ProcessRunner>,
        )),
        Arc::new(ImageMagickEncoder::new(
            Arc::clone(&locator) as Arc<dyn ToolLocator>,
            Arc::clone(&runner) as Arc<dyn ProcessRunner>,
        )),
    ];
    let orchestrator = ConversionOrchestrator::new(encoders, Arc::new(DummyTaskbar), None);

    // 1. Видео в AVI (H.264 + Opus->MP3 fallback) + Аудио FLAC->AAC(QAAC) + Фото PNG->AVIF
    let mut settings = AppSettings {
        video_format_index: 4,       // AVI
        video_audio_copy_index: 1,   // Перекодировать
        video_audio_format_index: 1, // OPUS (в AVI автоматически станет MP3)
        audio_format_index: 0,       // AAC
        audio_aac_encoder_index: 1,  // QAAC
        photo_format_index: 3,       // AVIF
        use_suffix_video: true,
        suffix_video: "_conv".to_owned(),
        ..AppSettings::default()
    };

    let options = ConversionOptions::from_settings(&out_dir, &settings);
    let plan = build_conversion_plan(&[mkv_in.clone(), flac_in.clone(), png_in.clone()], &options);
    let cb: melcora_lib::ProgressCallback<melcora_lib::ConversionProgress> = Arc::new(|_| {});
    let results = orchestrator
        .execute_plan(&plan, cb.clone(), token.clone())
        .await;
    assert!(results.is_ok());
    if let Ok(list) = results {
        assert_eq!(list.len(), 3);
        for res in &list {
            assert!(res.is_success, "Ошибка задания: {:?}", res.error_message);
            assert!(res.output_file_path.as_ref().is_some_and(|p| p.is_file()));
        }
        assert!(out_dir.join("clip_conv.avi").is_file());
        assert!(out_dir.join("tone.m4a").is_file());
        assert!(out_dir.join("pic.avif").is_file());
    }

    // 2. MP3 -> ALAC (через refalac64 с предварительным декодированием) и честный отказ HEIC без записи фальшивки
    settings.audio_format_index = 5; // ALAC
    settings.photo_format_index = 4; // HEIC
    settings.use_suffix_audio = true;
    settings.suffix_audio = "_alac".to_owned();
    let options2 = ConversionOptions::from_settings(&out_dir, &settings);
    let plan2 = build_conversion_plan(&[mp3_in, png_in], &options2);
    let results2 = orchestrator.execute_plan(&plan2, cb, token).await;
    assert!(results2.is_ok());
    if let Ok(list) = results2 {
        assert_eq!(list.len(), 2);
        let audio_res = list.iter().find(|r| r.output_file_path.is_some());
        assert!(audio_res.is_some_and(|r| r.is_success));
        assert!(out_dir.join("tone_alac.m4a").is_file());

        let heic_res = list.iter().find(|r| !r.is_success);
        assert!(heic_res.is_some());
        assert!(!out_dir.join("pic.heic").exists());
    }
}
