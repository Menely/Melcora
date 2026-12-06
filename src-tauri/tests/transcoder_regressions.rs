//! Transcoder validation, publication, progress, and cancellation regressions.
use melcora_lib::transcoder::{TranscodeOptions, build_arguments};
use std::path::Path;

#[test]
fn rejects_incompatible_container_without_changing_user_choices() {
    let mut options = TranscodeOptions {
        container: "webm".into(),
        ..Default::default()
    };
    assert!(options.validate().is_err());
    options.codec = "vp9".into();
    options.preset = "3".into();
    options.audio_mode = "opus".into();
    options.subtitle_mode = "text".into();
    assert!(options.validate().is_ok());
}

#[test]
fn arguments_encode_video_and_keep_paths_as_individual_arguments() {
    let options = TranscodeOptions::default();
    let args = build_arguments(
        &options,
        Path::new("input file.mkv"),
        Path::new("output file.mkv"),
    );
    assert!(args.windows(2).any(|p| p == ["-c:v", "libx264"]));
    assert!(args.windows(2).any(|p| p == ["-crf", "23"]));
    assert!(!args.iter().any(|a| a == "--"));
    assert!(args.last().is_some_and(|p| p.ends_with("output file.mkv")));
}

#[test]
fn rejects_arbitrary_presets_and_quality_outside_codec_range() {
    let mut options = TranscodeOptions {
        preset: "medium -y".into(),
        ..Default::default()
    };
    assert!(options.validate().is_err());
    options.preset = "medium".into();
    options.quality = 52;
    assert!(options.validate().is_err());
}
use async_trait::async_trait;
use melcora_lib::transcoder::Transcoder;
use melcora_lib::{
    OutputCallback, PortableToolLocator, ProcessOutput, ProcessRequest, ProcessRunner,
    exe_file_name,
};
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

struct FakeRunner {
    create_output: bool,
    wait_for_cancel: bool,
    started: tokio::sync::Notify,
}
#[async_trait]
impl ProcessRunner for FakeRunner {
    async fn run(
        &self,
        request: ProcessRequest,
        token: CancellationToken,
        callback: Option<OutputCallback>,
    ) -> melcora_lib::Result<ProcessOutput> {
        let probe = request
            .executable_path
            .file_stem()
            .is_some_and(|s| s.to_string_lossy().contains("ffprobe"));
        if !probe {
            let path = request
                .arguments
                .last()
                .ok_or_else(|| melcora_lib::MelcoraError::InvalidInput("Missing output".into()))?;
            if self.create_output {
                tokio::fs::write(path, b"encoded output").await?;
            }
            if let Some(callback) = callback {
                callback("frame=12 time=00:00:00.500");
            }
            self.started.notify_one();
            if self.wait_for_cancel {
                token.cancelled().await;
                return Err(melcora_lib::MelcoraError::Cancelled);
            }
            tokio::task::yield_now().await;
        }
        Ok(ProcessOutput {
            exit_code: 0,
            standard_output: if probe { "1.0".into() } else { String::new() },
            standard_error: String::new(),
            is_output_truncated: false,
        })
    }
}
fn fixture_tools(root: &Path) -> std::io::Result<PortableToolLocator> {
    let dir = root.join("tools").join("ffmpeg");
    std::fs::create_dir_all(&dir)?;
    for binary in ["m-ffmpeg", "m-ffprobe"] {
        let path = dir.join(exe_file_name(binary));
        std::fs::write(&path, b"mock")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(PortableToolLocator::from_base_dir(root))
}
#[tokio::test]
async fn parallel_same_name_jobs_publish_distinct_outputs_and_complete_progress()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let tools = Arc::new(fixture_tools(dir.path())?);
    let mut inputs = Vec::new();
    for name in ["first", "second"] {
        let parent = dir.path().join(name);
        std::fs::create_dir_all(&parent)?;
        let path = parent.join("video.mkv");
        std::fs::write(&path, b"original")?;
        inputs.push(path);
    }
    let runner = Arc::new(FakeRunner {
        create_output: true,
        wait_for_cancel: false,
        started: tokio::sync::Notify::new(),
    });
    let service = Transcoder::new(tools, runner, None);
    let options = TranscodeOptions {
        save_alongside_original: false,
        output_directory: dir.path().join("output"),
        max_concurrent: 2,
        ..Default::default()
    };
    let reports = Arc::new(Mutex::new(Vec::new()));
    let events = reports.clone();
    let result = service
        .execute(
            inputs.clone(),
            options,
            Arc::new(move |r| {
                events.lock().unwrap_or_else(|e| e.into_inner()).push(r);
            }),
            CancellationToken::new(),
        )
        .await?;
    assert_eq!(result.len(), 2);
    assert!(result.iter().all(|r| r.is_success));
    assert_ne!(result[0].output_file_path, result[1].output_file_path);
    assert!(
        result
            .iter()
            .all(|r| r.output_file_path.as_ref().is_some_and(|p| p.is_file()))
    );
    for path in inputs {
        assert_eq!(std::fs::read(path)?, b"original");
    }
    assert!(
        reports
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .any(|r| r.completed_jobs == 2 && r.overall_percent == Some(100.0))
    );
    Ok(())
}
#[tokio::test]
async fn successful_process_without_file_is_failure_and_never_publishes()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("input.mkv");
    std::fs::write(&input, b"original")?;
    let service = Transcoder::new(
        Arc::new(fixture_tools(dir.path())?),
        Arc::new(FakeRunner {
            create_output: false,
            wait_for_cancel: false,
            started: tokio::sync::Notify::new(),
        }),
        None,
    );
    let result = service
        .execute(
            vec![input],
            TranscodeOptions::default(),
            Arc::new(|_| {}),
            CancellationToken::new(),
        )
        .await?;
    assert!(!result[0].is_success);
    assert!(!dir.path().join("input_transcoded.mkv").exists());
    Ok(())
}
#[tokio::test]
async fn cancellation_removes_partial_output_before_returning()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("input.mkv");
    std::fs::write(&input, b"original")?;
    let runner = Arc::new(FakeRunner {
        create_output: true,
        wait_for_cancel: true,
        started: tokio::sync::Notify::new(),
    });
    let service = Transcoder::new(Arc::new(fixture_tools(dir.path())?), runner.clone(), None);
    let token = CancellationToken::new();
    let cancelled = token.clone();
    let notify = runner.clone();
    let cancel = tokio::spawn(async move {
        notify.started.notified().await;
        cancelled.cancel();
    });
    assert!(matches!(
        service
            .execute(
                vec![input.clone()],
                TranscodeOptions::default(),
                Arc::new(|_| {}),
                token
            )
            .await,
        Err(melcora_lib::MelcoraError::Cancelled)
    ));
    cancel.await?;
    assert_eq!(std::fs::read(input)?, b"original");
    assert!(
        !std::fs::read_dir(dir.path())?
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".tmp-"))
    );
    Ok(())
}

#[tokio::test]
async fn cancelling_after_a_completed_job_preserves_its_output_result()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let mut files = Vec::new();
    for name in ["first.mkv", "second.mkv"] {
        let path = dir.path().join(name);
        std::fs::write(&path, b"original")?;
        files.push(path);
    }
    let service = Transcoder::new(
        Arc::new(fixture_tools(dir.path())?),
        Arc::new(FakeRunner {
            create_output: true,
            wait_for_cancel: false,
            started: tokio::sync::Notify::new(),
        }),
        None,
    );
    let token = CancellationToken::new();
    let cancel = token.clone();
    let results = service
        .execute(
            files,
            TranscodeOptions::default(),
            Arc::new(move |event| {
                if event.completed_jobs == 1 {
                    cancel.cancel();
                }
            }),
            token,
        )
        .await?;
    assert_eq!(results.len(), 1);
    assert!(results[0].is_success);
    assert!(
        results[0]
            .output_file_path
            .as_ref()
            .is_some_and(|path| path.is_file())
    );
    assert!(!dir.path().join("second_transcoded.mkv").exists());
    Ok(())
}

#[test]
fn validates_and_builds_extended_encoding_and_stream_arguments() {
    let options = TranscodeOptions {
        rate_control: "bitrate".into(),
        video_bitrate_kbps: 5000,
        pixel_format: "yuv420p10le".into(),
        resolution: "1080p".into(),
        fps: "60".into(),
        tune: "animation".into(),
        audio_mode: "aac".into(),
        audio_channels: "stereo".into(),
        preserve_metadata: false,
        ..Default::default()
    };
    assert!(options.validate().is_ok());

    let args = build_arguments(&options, Path::new("in.mkv"), Path::new("out.mkv"));
    assert!(args.windows(2).any(|p| p == ["-b:v", "5000k"]));
    assert!(!args.iter().any(|a| a == "-crf"));
    assert!(args.windows(2).any(|p| p == ["-pix_fmt", "yuv420p10le"]));
    assert!(
        args.windows(2)
            .any(|p| p == ["-vf", "scale=-2:'min(ih,1080)':flags=lanczos"])
    );
    assert!(args.windows(2).any(|p| p == ["-r", "60"]));
    assert!(args.windows(2).any(|p| p == ["-tune", "animation"]));
    assert!(args.windows(2).any(|p| p == ["-ac", "2"]));
    assert!(args.windows(2).any(|p| p == ["-map_metadata", "-1"]));
    assert!(args.windows(2).any(|p| p == ["-map_chapters", "-1"]));
}

#[test]
fn hardware_accelerators_and_original_container_build_valid_arguments() {
    let nvenc = TranscodeOptions {
        container: "original".into(),
        accelerator: "nvenc".into(),
        codec: "hevc".into(),
        preset: "p5".into(),
        quality: 24,
        ..Default::default()
    };
    assert!(nvenc.validate().is_ok());
    let mp4_args = build_arguments(&nvenc, Path::new("clip.mp4"), Path::new("clip_out.mp4"));
    assert!(mp4_args.windows(2).any(|p| p == ["-c:v", "hevc_nvenc"]));
    assert!(mp4_args.windows(2).any(|p| p == ["-preset", "p5"]));
    assert!(mp4_args.windows(2).any(|p| p == ["-cq", "24"]));
    assert!(mp4_args.windows(2).any(|p| p == ["-tag:v", "hvc1"]));

    let amf = TranscodeOptions {
        accelerator: "amf".into(),
        codec: "h264".into(),
        preset: "quality".into(),
        quality: 22,
        ..Default::default()
    };
    assert!(amf.validate().is_ok());
    let amf_args = build_arguments(&amf, Path::new("clip.mkv"), Path::new("out.mkv"));
    assert!(amf_args.windows(2).any(|p| p == ["-c:v", "h264_amf"]));
    assert!(amf_args.windows(2).any(|p| p == ["-quality", "quality"]));
    assert!(amf_args.windows(2).any(|p| p == ["-rc", "cqp"]));

    let device = std::env::temp_dir().join("renderD129");
    let vaapi = TranscodeOptions {
        accelerator: "vaapi".into(),
        vaapi_device: Some(device.clone()),
        codec: "h264".into(),
        preset: "balanced".into(),
        ..Default::default()
    };
    assert!(vaapi.validate().is_ok());
    let vaapi_args = build_arguments(&vaapi, Path::new("clip.mkv"), Path::new("out.mkv"));
    assert!(
        vaapi_args
            .windows(2)
            .any(|p| p[0] == "-vaapi_device" && Path::new(&p[1]) == device)
    );
    assert!(vaapi_args.windows(2).any(|p| p == ["-c:v", "h264_vaapi"]));

    let vt = TranscodeOptions {
        accelerator: "videotoolbox".into(),
        codec: "hevc".into(),
        preset: "balanced".into(),
        ..Default::default()
    };
    assert!(vt.validate().is_ok());
    let vt_args = build_arguments(&vt, Path::new("clip.mkv"), Path::new("out.mkv"));
    assert!(
        vt_args
            .windows(2)
            .any(|p| p == ["-c:v", "hevc_videotoolbox"])
    );
}

#[test]
fn handbrake_filters_profiles_cfr_and_loudnorm_order_cleanly() {
    let options = TranscodeOptions {
        accelerator: "cpu".into(),
        codec: "hevc".into(),
        preset: "slow".into(),
        resolution: "1080p".into(),
        fps: "30".into(),
        fps_mode: "cfr".into(),
        encoder_profile: "main10".into(),
        deinterlace: "yadif".into(),
        deblock: "weak".into(),
        denoise: "medium".into(),
        sharpen: "light".into(),
        grayscale: true,
        audio_mode: "aac".into(),
        audio_normalize_mode: "ebu".into(),
        ..Default::default()
    };
    assert!(options.validate().is_ok());
    let args = build_arguments(
        &options,
        Path::new("interlaced.mkv"),
        Path::new("clean.mkv"),
    );
    assert!(args.windows(2).any(|p| p == [
        "-vf",
        "yadif=mode=0,deblock=filter=weak:block=4,hqdn3d=3:2:6:4,scale=-2:'min(ih,1080)':flags=lanczos,unsharp=5:5:0.4:5:5:0.0,hue=s=0"
    ]));
    assert!(args.windows(2).any(|p| p == ["-profile:v", "main10"]));
    assert!(args.windows(2).any(|p| p == ["-pix_fmt", "yuv420p10le"]));
    assert!(args.windows(2).any(|p| p == ["-fps_mode", "cfr"]));
    assert!(
        args.windows(2)
            .any(|p| p == ["-af", "loudnorm=I=-23:TP=-2:LRA=7"])
    );

    let amf_baseline = TranscodeOptions {
        accelerator: "amf".into(),
        codec: "h264".into(),
        preset: "balanced".into(),
        encoder_profile: "baseline".into(),
        audio_mode: "copy".into(),
        audio_normalize_mode: "web".into(),
        ..Default::default()
    };
    assert!(amf_baseline.validate().is_ok());
    let amf_args = build_arguments(&amf_baseline, Path::new("in.mkv"), Path::new("out.mkv"));
    assert!(
        amf_args
            .windows(2)
            .any(|p| p == ["-profile:v", "constrained_baseline"])
    );
    assert!(!amf_args.iter().any(|a| a == "-af"));

    let bad_h264_10bit = TranscodeOptions {
        codec: "h264".into(),
        pixel_format: "yuv420p10le".into(),
        encoder_profile: "high".into(),
        ..Default::default()
    };
    assert!(bad_h264_10bit.validate().is_err());

    let avi_original = TranscodeOptions {
        container: "original".into(),
        ..Default::default()
    };
    let avi_args = build_arguments(
        &avi_original,
        Path::new("old.avi"),
        Path::new("old_out.avi"),
    );
    assert!(avi_args.iter().any(|a| a == "-sn"));

    let bad_main10 = TranscodeOptions {
        codec: "hevc".into(),
        pixel_format: "yuv420p".into(),
        encoder_profile: "main10".into(),
        ..Default::default()
    };
    assert!(bad_main10.validate().is_err());

    let bad_filter = TranscodeOptions {
        deinterlace: "unknown".into(),
        ..Default::default()
    };
    assert!(bad_filter.validate().is_err());
}

#[test]
fn cropdetect_parses_bounding_union_skips_full_frame_and_inserts_before_scale() {
    use melcora_lib::transcoder::{
        CropRect, build_arguments_with_crop, compute_sample_offsets, parse_cropdetect_output,
    };

    let offsets_long = compute_sample_offsets(std::time::Duration::from_secs(100));
    assert_eq!(offsets_long.len(), 5);
    for (got, expected) in offsets_long.iter().zip([10.0, 28.0, 50.0, 72.0, 88.0]) {
        assert!((got - expected).abs() < 1e-6);
    }
    let offsets_short = compute_sample_offsets(std::time::Duration::from_secs(2));
    assert_eq!(offsets_short.len(), 2);
    for (got, expected) in offsets_short.iter().zip([0.5, 1.3]) {
        assert!((got - expected).abs() < 1e-6);
    }
    assert_eq!(compute_sample_offsets(std::time::Duration::ZERO), vec![0.0]);

    let letterbox_stderr = "\
Stream #0:0(und): Video: h264, yuv420p, 1920x1080 [SAR 1:1 DAR 16:9], 24 fps
[Parsed_cropdetect_0] x1:0 x2:1919 y1:140 y2:939 w:1920 h:800 x:0 y:140 crop=1920:800:0:140
[Parsed_cropdetect_0] x1:0 x2:1919 y1:138 y2:941 w:1920 h:804 x:0 y:138 crop=1920:804:0:138";
    let crop = CropRect {
        width: 1920,
        height: 804,
        x: 0,
        y: 138,
    };
    assert_eq!(parse_cropdetect_output(letterbox_stderr), Some(crop));

    let full_frame_stderr = "\
Stream #0:0(und): Video: h264, yuv420p, 1920x1080, 24 fps
[Parsed_cropdetect_0] crop=1920:1080:0:0";
    assert_eq!(parse_cropdetect_output(full_frame_stderr), None);

    let options = TranscodeOptions {
        deinterlace: "yadif".into(),
        resolution: "720p".into(),
        crop_black_bars: true,
        ..Default::default()
    };
    let args = build_arguments_with_crop(
        &options,
        Path::new("movie.mkv"),
        Path::new("movie_out.mkv"),
        Some(crop),
    );
    assert!(args.windows(2).any(|p| p
        == [
            "-vf",
            "yadif=mode=0,crop=1920:804:0:138,scale=-2:'min(ih,720)':flags=lanczos"
        ]));
}

#[tokio::test]
async fn crop_black_bars_runs_cropdetect_and_passes_crop_to_encoder() -> melcora_lib::Result<()> {
    struct CropFakeRunner {
        seen_commands: Arc<Mutex<Vec<Vec<String>>>>,
    }
    #[async_trait]
    impl ProcessRunner for CropFakeRunner {
        async fn run(
            &self,
            request: ProcessRequest,
            _token: CancellationToken,
            _callback: Option<OutputCallback>,
        ) -> melcora_lib::Result<ProcessOutput> {
            if let Ok(mut guard) = self.seen_commands.lock() {
                guard.push(request.arguments.clone());
            }
            let is_probe = request
                .executable_path
                .file_stem()
                .is_some_and(|s| s.to_string_lossy().contains("ffprobe"));
            let is_cropdetect = request.arguments.iter().any(|a| a.contains("cropdetect="));
            if !is_probe && !is_cropdetect {
                let output = request.arguments.last().ok_or_else(|| {
                    melcora_lib::MelcoraError::InvalidInput("Missing output".into())
                })?;
                tokio::fs::write(output, b"cropped video").await?;
            }
            Ok(ProcessOutput {
                exit_code: 0,
                standard_output: if is_probe {
                    "10.0".into()
                } else {
                    String::new()
                },
                standard_error: if is_cropdetect {
                    "Stream #0:0: Video: h264, yuv420p, 1920x1080\n\
                     [Parsed_cropdetect_0] crop=1440:1080:240:0"
                        .into()
                } else {
                    String::new()
                },
                is_output_truncated: false,
            })
        }
    }

    let root = tempfile::tempdir()?;
    let tools = fixture_tools(root.path())?;
    let input = root.path().join("pillarbox.mkv");
    std::fs::write(&input, b"video")?;
    let commands = Arc::new(Mutex::new(Vec::new()));
    let runner = Arc::new(CropFakeRunner {
        seen_commands: commands.clone(),
    });
    let transcoder = Transcoder::new(Arc::new(tools), runner, None);
    let options = TranscodeOptions {
        crop_black_bars: true,
        resolution: "720p".into(),
        save_alongside_original: true,
        ..Default::default()
    };
    let results = transcoder
        .execute(
            vec![input],
            options,
            Arc::new(|_| {}),
            CancellationToken::new(),
        )
        .await?;
    assert_eq!(results.len(), 1);
    assert!(results[0].is_success);
    let has_crop_args = commands.lock().is_ok_and(|recorded| {
        recorded.iter().any(|args| {
            args.windows(2).any(|p| {
                p == [
                    "-vf",
                    "crop=1440:1080:240:0,scale=-2:'min(ih,720)':flags=lanczos",
                ]
            })
        })
    });
    let seek_count = commands.lock().map_or(0, |recorded| {
        recorded
            .iter()
            .filter(|args| {
                args.iter()
                    .any(|a| a == "cropdetect=limit=24:round=2:reset=0")
            })
            .count()
    });
    assert_eq!(seek_count, 5);
    assert!(has_crop_args);
    Ok(())
}

#[test]
fn lossless_rate_control_validates_supported_encoders_and_builds_expected_flags() {
    let x264 = TranscodeOptions {
        accelerator: "cpu".into(),
        codec: "h264".into(),
        rate_control: "lossless".into(),
        encoder_profile: "high".into(),
        ..Default::default()
    };
    assert!(x264.validate().is_ok());
    let x264_args = build_arguments(&x264, Path::new("in.mkv"), Path::new("out.mkv"));
    assert!(x264_args.windows(2).any(|p| p == ["-qp", "0"]));
    assert!(!x264_args.iter().any(|a| a == "-profile:v"));

    let x265 = TranscodeOptions {
        accelerator: "cpu".into(),
        codec: "hevc".into(),
        rate_control: "lossless".into(),
        ..Default::default()
    };
    assert!(x265.validate().is_ok());
    let x265_args = build_arguments(&x265, Path::new("in.mkv"), Path::new("out.mkv"));
    assert!(
        x265_args
            .windows(2)
            .any(|p| p == ["-x265-params", "lossless=1"])
    );

    let nvenc = TranscodeOptions {
        accelerator: "nvenc".into(),
        codec: "hevc".into(),
        preset: "p4".into(),
        rate_control: "lossless".into(),
        ..Default::default()
    };
    assert!(nvenc.validate().is_ok());
    let nvenc_args = build_arguments(&nvenc, Path::new("in.mkv"), Path::new("out.mkv"));
    assert!(nvenc_args.windows(2).any(|p| p == ["-tune", "lossless"]));
    assert!(nvenc_args.windows(2).any(|p| p == ["-rc", "constqp"]));
    assert!(nvenc_args.windows(2).any(|p| p == ["-qp", "0"]));

    let unsupported_av1 = TranscodeOptions {
        accelerator: "cpu".into(),
        codec: "av1".into(),
        preset: "6".into(),
        rate_control: "lossless".into(),
        ..Default::default()
    };
    assert!(unsupported_av1.validate().is_err());
}
