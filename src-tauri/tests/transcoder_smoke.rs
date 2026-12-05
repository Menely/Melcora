//! Opt-in end-to-end checks against an explicitly supplied portable FFmpeg bundle.
use melcora_lib::transcoder::{TranscodeOptions, Transcoder};
use melcora_lib::{
    PortableToolLocator, ProcessRequest, ProcessRunner, SystemProcessRunner, ToolLocator,
};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

#[tokio::test]
#[ignore = "Requires MELCORA_TRANSCODER_BUNDLE pointing to a directory containing tools/"]
async fn portable_encoders_produce_valid_video_without_modifying_input()
-> Result<(), Box<dyn std::error::Error>> {
    let bundle =
        PathBuf::from(std::env::var_os("MELCORA_TRANSCODER_BUNDLE").ok_or("Bundle path not set")?);
    let root = tempfile::tempdir()?;
    let locator = Arc::new(PortableToolLocator::from_base_dir(bundle));
    let runner = Arc::new(SystemProcessRunner::with_temp_directory(
        root.path().join("temp"),
    ));
    let source = root.path().join("source video.mkv");
    let subtitles = root.path().join("source subtitles.srt");
    std::fs::write(
        &subtitles,
        "1\n00:00:00,000 --> 00:00:00,500\nPortable transcoder\n",
    )?;
    let mut generate = ProcessRequest::new(
        locator.ffmpeg_path()?,
        vec![
            "-nostdin".into(),
            "-v".into(),
            "error".into(),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "testsrc2=size=128x96:rate=12".into(),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "sine=frequency=440:sample_rate=48000".into(),
            "-i".into(),
            subtitles.to_string_lossy().into_owned(),
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "1:a:0".into(),
            "-map".into(),
            "2:s:0".into(),
            "-t".into(),
            "0.5".into(),
            "-c:v".into(),
            "ffv1".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
            "-c:s".into(),
            "srt".into(),
            source.to_string_lossy().into_owned(),
        ],
    );
    generate.timeout = Some(Duration::from_secs(30));
    let generated = runner.run(generate, CancellationToken::new(), None).await?;
    assert!(generated.is_success(), "{}", generated.standard_error);
    let original = std::fs::read(&source)?;
    let service = Transcoder::new(locator.clone(), runner.clone(), None);
    for (codec, container, preset, expected) in [
        ("h264", "mkv", "ultrafast", "h264"),
        ("hevc", "mp4", "ultrafast", "hevc"),
        ("av1", "webm", "12", "av1"),
        ("vp9", "webm", "5", "vp9"),
    ] {
        let options = TranscodeOptions {
            codec: codec.into(),
            container: container.into(),
            preset: preset.into(),
            audio_mode: match container {
                "mp4" => "aac",
                "webm" => "opus",
                _ => "copy",
            }
            .into(),
            subtitle_mode: if container == "mkv" { "copy" } else { "text" }.into(),
            save_alongside_original: false,
            output_directory: root.path().join(codec),
            ..TranscodeOptions::default()
        };
        let results = service
            .execute(
                vec![source.clone()],
                options,
                Arc::new(|_| {}),
                CancellationToken::new(),
            )
            .await?;
        assert_eq!(results.len(), 1);
        assert!(
            results[0].is_success,
            "{codec}: {:?}",
            results[0].error_message
        );
        let output = results[0]
            .output_file_path
            .as_ref()
            .ok_or("Missing output path")?;
        assert!(std::fs::metadata(output)?.len() > 0);
        let mut probe = ProcessRequest::new(
            locator.ffprobe_path()?,
            vec![
                "-v".into(),
                "error".into(),
                "-show_entries".into(),
                "stream=codec_name,codec_type".into(),
                "-of".into(),
                "json".into(),
                output.to_string_lossy().into_owned(),
            ],
        );
        probe.timeout = Some(Duration::from_secs(30));
        let output = runner
            .run_structured(probe, CancellationToken::new())
            .await?;
        assert!(output.is_success(), "{}", output.standard_error);
        let json: serde_json::Value = serde_json::from_str(&output.standard_output)?;
        assert_eq!(json["streams"][0]["codec_name"], expected);
        let streams = json["streams"].as_array().ok_or("Missing stream list")?;
        assert!(streams.iter().any(|s| s["codec_type"] == "audio"
            && s["codec_name"]
                == match container {
                    "mp4" => "aac",
                    "webm" => "opus",
                    _ => "pcm_s16le",
                }));
        assert!(streams.iter().any(|s| s["codec_type"] == "subtitle"
            && s["codec_name"]
                == match container {
                    "mp4" => "mov_text",
                    "webm" => "webvtt",
                    _ => "subrip",
                }));
        assert_eq!(std::fs::read(&source)?, original);
    }
    Ok(())
}
