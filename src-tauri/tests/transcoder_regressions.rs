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
