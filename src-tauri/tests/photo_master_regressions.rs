//! Photo Master validation, argument generation, per-file override, and target-size regressions.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use melcora_lib::photo_master::{
    ImageCropRect, MagickEncodeOverride, PhotoMasterJobInput, PhotoMasterOptions,
    PhotoMasterService, build_arguments, can_copy_untouched, parse_trim_probe_output,
};
use melcora_lib::{
    OutputCallback, PortableToolLocator, ProcessOutput, ProcessRequest, ProcessRunner,
    exe_file_name,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

#[test]
fn parses_black_border_trim_probe_and_rejects_degenerate_boxes() {
    assert_eq!(
        parse_trim_probe_output("1920x800+0+140|1920|1080"),
        Some(ImageCropRect {
            width: 1920,
            height: 800,
            x: 0,
            y: 140
        })
    );
    // Border smaller than 2 px is ignored.
    assert_eq!(parse_trim_probe_output("1920x1079+0+0|1920|1080"), None);
    // Degenerate box (< 25% of width/height) is rejected.
    assert_eq!(parse_trim_probe_output("100x100+0+0|1920|1080"), None);
}

#[test]
fn detects_untouched_copy_vs_reencode_needs() {
    let mut opts = PhotoMasterOptions {
        save_alongside_original: true,
        ..Default::default()
    };
    let jpg = Path::new("photo.jpg");
    assert!(can_copy_untouched(&opts, jpg, None));

    opts.resize_mode = "width".into();
    assert!(!can_copy_untouched(&opts, jpg, None));

    opts.resize_mode = "none".into();
    opts.strip_metadata = true;
    assert!(!can_copy_untouched(&opts, jpg, None));

    opts.strip_metadata = false;
    assert!(!can_copy_untouched(
        &opts,
        jpg,
        Some(ImageCropRect {
            width: 1000,
            height: 800,
            x: 0,
            y: 100
        })
    ));
}

#[test]
fn builds_magick_arguments_for_lossless_resize_and_cover_crop() {
    let opts = PhotoMasterOptions {
        format: "webp".into(),
        compression_mode: "none".into(),
        resize_mode: "width".into(),
        width: 1280,
        without_enlargement: true,
        strip_metadata: true,
        preserve_icc: true,
        save_alongside_original: true,
        ..Default::default()
    };
    let crop = Some(ImageCropRect {
        width: 1800,
        height: 900,
        x: 60,
        y: 90,
    });
    let args = build_arguments(
        &opts,
        Path::new("input.png"),
        Path::new("out.webp"),
        "webp",
        crop,
        true,
        MagickEncodeOverride::default(),
    );
    assert!(args.windows(2).any(|w| w == ["-crop", "1800x900+60+90"]));
    assert!(args.windows(2).any(|w| w == ["-resize", "1280>"]));
    assert!(args.windows(2).any(|w| w == ["+profile", "!icc,*"]));
    assert!(
        args.windows(2)
            .any(|w| w == ["-define", "webp:lossless=true"])
    );
}

struct MockMagickRunner {
    calls: Arc<Mutex<Vec<Vec<String>>>>,
}

#[async_trait]
impl ProcessRunner for MockMagickRunner {
    async fn run(
        &self,
        request: ProcessRequest,
        token: CancellationToken,
        _on_output: Option<OutputCallback>,
    ) -> melcora_lib::Result<ProcessOutput> {
        if token.is_cancelled() {
            return Err(melcora_lib::MelcoraError::Cancelled);
        }
        self.calls.lock().unwrap().push(request.arguments.clone());

        let out_path = PathBuf::from(request.arguments.last().unwrap());
        let colors = request
            .arguments
            .windows(2)
            .find(|w| w[0] == "-colors")
            .and_then(|w| w[1].parse::<usize>().ok());
        let quality = request
            .arguments
            .windows(2)
            .find(|w| w[0] == "-quality")
            .and_then(|w| w[1].parse::<usize>().ok())
            .unwrap_or(100);

        let payload_len = match colors {
            Some(c) => c * 150, // e.g., 256 -> 38.4KB, 64 -> 9.6KB
            None if out_path.extension().and_then(|e| e.to_str()) == Some("png") => 40_000,
            None => quality * 200, // e.g., q=95 -> 19KB, q=50 -> 10KB, q=25 -> 5KB
        };
        tokio::fs::write(&out_path, vec![b'x'; payload_len]).await?;
        Ok(ProcessOutput {
            exit_code: 0,
            standard_output: String::new(),
            standard_error: String::new(),
            is_output_truncated: false,
        })
    }

    async fn run_structured(
        &self,
        request: ProcessRequest,
        token: CancellationToken,
    ) -> melcora_lib::Result<ProcessOutput> {
        if token.is_cancelled() {
            return Err(melcora_lib::MelcoraError::Cancelled);
        }
        self.calls.lock().unwrap().push(request.arguments.clone());
        Ok(ProcessOutput {
            exit_code: 0,
            standard_output: "1800x800+60+140|1920|1080\n".to_owned(),
            standard_error: String::new(),
            is_output_truncated: false,
        })
    }
}

async fn create_mock_magick(base_dir: &Path) -> std::io::Result<()> {
    let tools_dir = base_dir.join("tools").join("imagemagick");
    tokio::fs::create_dir_all(&tools_dir).await?;
    let binary = tools_dir.join(exe_file_name("magick"));
    tokio::fs::write(&binary, b"stub").await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).await?;
    }
    Ok(())
}

#[tokio::test]
async fn executes_per_file_overrides_and_target_size_binary_search() {
    let dir = tempfile::TempDir::new().unwrap();
    create_mock_magick(dir.path()).await.unwrap();

    let src_copy = dir.path().join("untouched.jpg");
    let src_fit = dir.path().join("compress_target.jpg");
    let src_resize = dir.path().join("resize_only.png");
    let out_dir = dir.path().join("out");
    tokio::fs::write(&src_copy, b"raw-jpg-bytes").await.unwrap();
    tokio::fs::write(&src_fit, vec![b'a'; 40_000])
        .await
        .unwrap();
    tokio::fs::write(&src_resize, vec![b'b'; 20_000])
        .await
        .unwrap();

    let calls = Arc::new(Mutex::new(Vec::new()));
    let runner: Arc<dyn ProcessRunner> = Arc::new(MockMagickRunner {
        calls: Arc::clone(&calls),
    });
    let locator: Arc<dyn melcora_lib::ToolLocator> =
        Arc::new(PortableToolLocator::from_base_dir(dir.path()));
    let service = PhotoMasterService::new(locator, runner, None);

    let default_opts = PhotoMasterOptions {
        output_directory: out_dir.to_string_lossy().into_owned(),
        compression_mode: "none".into(),
        resize_mode: "none".into(),
        max_concurrent: 1,
        ..Default::default()
    };

    // File 2 overrides with targetSize=12 KB (12288 bytes -> mock quality<=61 fits) + crop.
    let mut fit_opts = default_opts.clone();
    fit_opts.format = "webp".into();
    fit_opts.compression_mode = "targetSize".into();
    fit_opts.target_size_kb = 12;
    fit_opts.min_quality = 25;
    fit_opts.crop_black_bars = true;

    // File 3 overrides with resize only and no compression.
    let mut resize_opts = default_opts.clone();
    resize_opts.resize_mode = "width".into();
    resize_opts.width = 1280;
    resize_opts.compression_mode = "none".into();

    let items = vec![
        PhotoMasterJobInput {
            path: src_copy.clone(),
            options: None,
        },
        PhotoMasterJobInput {
            path: src_fit.clone(),
            options: Some(fit_opts),
        },
        PhotoMasterJobInput {
            path: src_resize.clone(),
            options: Some(resize_opts),
        },
    ];

    let results = service
        .execute(
            items,
            default_opts,
            Arc::new(|_| {}),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(results.len(), 3);
    assert!(results.iter().all(|r| r.is_success));

    // File 1 copied untouched.
    let out_copy = results[0].output_file_path.as_ref().unwrap();
    assert_eq!(tokio::fs::read(out_copy).await.unwrap(), b"raw-jpg-bytes");

    // File 2 targeted <= 12 KiB (12288 bytes) and landed close to limit via binary search.
    let out_fit = results[1].output_file_path.as_ref().unwrap();
    let fit_len = tokio::fs::metadata(out_fit).await.unwrap().len();
    assert!(
        (10_000..=12 * 1024).contains(&fit_len),
        "unexpected fit size: {fit_len}"
    );

    // File 3 resized without lossy compression flags.
    let recorded = calls.lock().unwrap();
    assert!(recorded.iter().any(|args| {
        args.windows(2).any(|w| w == ["-resize", "1280>"])
            && args
                .windows(2)
                .any(|w| w == ["-define", "png:compression-level=3"])
    }));
}

#[test]
fn validates_png_compression_and_builds_cover_and_strip_args() {
    let mut opts = PhotoMasterOptions {
        save_alongside_original: true,
        png_compression: 5,
        ..Default::default()
    };
    assert!(opts.validate().is_err());

    opts.png_compression = 9;
    opts.resize_mode = "cover".into();
    opts.width = 800;
    opts.height = 800;
    opts.strip_metadata = true;
    opts.preserve_icc = false;
    opts.format = "jpeg".into();
    opts.compression_mode = "none".into();
    assert!(opts.validate().is_ok());

    let args = build_arguments(
        &opts,
        Path::new("in.png"),
        Path::new("out.jpg"),
        "jpg",
        None,
        true,
        MagickEncodeOverride::default(),
    );
    assert!(args.windows(2).any(|w| w == ["-resize", "800x800^"]));
    assert!(args.windows(2).any(|w| w == ["-extent", "800x800"]));
    assert!(args.iter().any(|a| a == "-strip"));
    assert!(args.windows(2).any(|w| w == ["-sampling-factor", "4:4:4"]));
}

#[tokio::test]
async fn quantizes_png_target_size_rejects_bmp_and_leaves_zero_temp_leaks() {
    let dir = tempfile::TempDir::new().unwrap();
    create_mock_magick(dir.path()).await.unwrap();

    let src_png = dir.path().join("shot.png");
    let src_bmp = dir.path().join("raw.bmp");
    let out_dir = dir.path().join("out");
    tokio::fs::write(&src_png, vec![b'p'; 50_000])
        .await
        .unwrap();
    tokio::fs::write(&src_bmp, vec![b'b'; 50_000])
        .await
        .unwrap();

    let calls = Arc::new(Mutex::new(Vec::new()));
    let runner: Arc<dyn ProcessRunner> = Arc::new(MockMagickRunner {
        calls: Arc::clone(&calls),
    });
    let locator: Arc<dyn melcora_lib::ToolLocator> =
        Arc::new(PortableToolLocator::from_base_dir(dir.path()));
    let service = PhotoMasterService::new(locator, runner, None);

    let default_opts = PhotoMasterOptions {
        output_directory: out_dir.to_string_lossy().into_owned(),
        compression_mode: "targetSize".into(),
        target_size_kb: 12,
        max_concurrent: 1,
        ..Default::default()
    };

    let results = service
        .execute(
            vec![
                PhotoMasterJobInput {
                    path: src_png,
                    options: None,
                },
                PhotoMasterJobInput {
                    path: src_bmp,
                    options: None,
                },
            ],
            default_opts,
            Arc::new(|_| {}),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(results.len(), 2);
    assert!(results[0].is_success);
    let png_out = results[0].output_file_path.as_ref().unwrap();
    assert!(tokio::fs::metadata(png_out).await.unwrap().len() <= 12 * 1024);

    assert!(!results[1].is_success);
    assert!(
        results[1]
            .error_message
            .as_deref()
            .is_some_and(|m| m.contains("BMP"))
    );

    // Verify no temporary files leaked in output directory.
    let mut entries = tokio::fs::read_dir(&out_dir).await.unwrap();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(
            !name.contains(".tmp-") && !name.ends_with(".miff"),
            "Leaked temporary file in output directory: {name}"
        );
    }
}

#[tokio::test]
async fn untouched_copy_works_without_imagemagick_binary() {
    let dir = tempfile::TempDir::new().unwrap();
    let src = dir.path().join("clean.jpg");
    let out_dir = dir.path().join("out");
    tokio::fs::write(&src, b"jpeg-payload").await.unwrap();

    let calls = Arc::new(Mutex::new(Vec::new()));
    let runner: Arc<dyn ProcessRunner> = Arc::new(MockMagickRunner {
        calls: Arc::clone(&calls),
    });
    let locator: Arc<dyn melcora_lib::ToolLocator> =
        Arc::new(PortableToolLocator::from_base_dir(dir.path()));
    let service = PhotoMasterService::new(locator, runner, None);

    let opts = PhotoMasterOptions {
        output_directory: out_dir.to_string_lossy().into_owned(),
        compression_mode: "none".into(),
        resize_mode: "none".into(),
        ..Default::default()
    };

    let results = service
        .execute(
            vec![PhotoMasterJobInput {
                path: src,
                options: None,
            }],
            opts,
            Arc::new(|_| {}),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert!(results[0].is_success);
    assert!(calls.lock().unwrap().is_empty());
}
