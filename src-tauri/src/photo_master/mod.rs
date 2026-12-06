//! Batch image processing service (`Photo Master`) with per-file option overrides,
//! black-border detection, resizing, metadata stripping, and target-size fitting.

mod crop;
mod options;

pub use crop::{ImageCropRect, parse_trim_probe_output};
pub use options::{
    MagickEncodeOverride, PhotoMasterOptions, build_arguments, build_prepare_arguments,
    can_copy_untouched, canonical_format_family, resolve_output_extension,
};

use crate::encoders::BatchProgressTracker;
use crate::encoders::imagemagick::{parse_heic_write_support, parse_magick_progress};
use crate::portable::output_path::{
    OutputReservation, TempFileGuard, build_output_path_with_suffix, build_temp_output_path,
    ensure_directory, ensure_not_same_as_input, is_nonempty_file, truncate_text,
};
use crate::process::{current_pause_controller, with_pause_controller};
use crate::{
    ConversionJob, ConversionProgress, ConversionResult, MelcoraError, ProcessRequest,
    ProcessRunner, ProgressCallback, Result, StatisticsStore, StatsOperationKind, ToolLocator,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::{error, warn};

const ENCODING_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const HEIC_PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const PNG_QUANTIZE_PALETTES: &[u16] = &[256, 128, 64, 32, 16];

/// Per-file batch input allowing individual files to override global Photo Master options.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoMasterJobInput {
    /// Source image file path.
    pub path: PathBuf,
    /// Optional per-file settings overriding batch defaults.
    pub options: Option<PhotoMasterOptions>,
}

/// Stateless batch image processing service backed by `ImageMagick`.
pub struct PhotoMasterService {
    locator: Arc<dyn ToolLocator>,
    runner: Arc<dyn ProcessRunner>,
    statistics: Option<Arc<StatisticsStore>>,
    heic_write_supported: Arc<OnceLock<bool>>,
}

struct MagickJobContext<'a> {
    magick_path: &'a Path,
    runner: &'a dyn ProcessRunner,
    job: &'a ConversionJob,
    file_name: &'a str,
    options: &'a PhotoMasterOptions,
    detected_crop: Option<ImageCropRect>,
    token: CancellationToken,
    started: Instant,
    on_progress: &'a ProgressCallback<ConversionProgress>,
}

impl PhotoMasterService {
    /// Constructs a Photo Master service with injectable dependencies.
    pub fn new(
        locator: Arc<dyn ToolLocator>,
        runner: Arc<dyn ProcessRunner>,
        statistics: Option<Arc<StatisticsStore>>,
    ) -> Self {
        Self {
            locator,
            runner,
            statistics,
            heic_write_supported: Arc::new(OnceLock::new()),
        }
    }

    /// Processes queued images respecting per-file option overrides and concurrency bounds.
    pub async fn execute(
        &self,
        items: Vec<PhotoMasterJobInput>,
        default_options: PhotoMasterOptions,
        on_progress: ProgressCallback<ConversionProgress>,
        token: CancellationToken,
    ) -> Result<Vec<ConversionResult>> {
        default_options.validate()?;
        if items.is_empty() || items.len() > 1000 {
            return Err(MelcoraError::InvalidInput(
                "Select between 1 and 1000 image files".into(),
            ));
        }

        let prepared_jobs = prepare_batch_jobs(items, &default_options)?;
        let total = prepared_jobs.len();
        let tracker = Arc::new(BatchProgressTracker::new(total));
        let pause = current_pause_controller();
        let max_concurrent = default_options.max_concurrent.clamp(1, 4);

        let mut running = JoinSet::new();
        let mut results = Vec::with_capacity(total);
        let mut next = prepared_jobs.into_iter().enumerate();
        let mut exhausted = false;

        loop {
            while !exhausted && !token.is_cancelled() && running.len() < max_concurrent {
                let Some((index, (job, effective))) = next.next() else {
                    exhausted = true;
                    break;
                };
                let deps = IndexedJobDeps {
                    locator: Arc::clone(&self.locator),
                    runner: Arc::clone(&self.runner),
                    heic_cache: Arc::clone(&self.heic_write_supported),
                    tracker: Arc::clone(&tracker),
                    callback: Arc::clone(&on_progress),
                    token: token.clone(),
                    pause: pause.clone(),
                };
                let task_pause = pause.clone();

                running.spawn(async move {
                    let future = run_indexed_job(index, total, job, effective, deps);
                    if let Some(ctrl) = task_pause {
                        with_pause_controller(ctrl, future).await
                    } else {
                        future.await
                    }
                });
            }

            if running.is_empty() {
                break;
            }

            match running.join_next().await {
                Some(Ok(Ok(res))) => results.push(res),
                Some(Ok(Err(MelcoraError::Cancelled))) => token.cancel(),
                Some(Ok(Err(error))) => {
                    token.cancel();
                    while running.join_next().await.is_some() {}
                    return Err(error);
                }
                Some(Err(error)) => {
                    token.cancel();
                    while running.join_next().await.is_some() {}
                    return Err(MelcoraError::InvalidInput(format!(
                        "Photo Master worker failed: {error}"
                    )));
                }
                None => break,
            }
        }

        if token.is_cancelled() && results.is_empty() {
            return Err(MelcoraError::Cancelled);
        }
        results.sort_by_key(|(idx, _)| *idx);
        let ordered: Vec<ConversionResult> = results.into_iter().map(|(_, res)| res).collect();
        record_batch_statistics(self.statistics.as_ref(), &ordered).await;
        Ok(ordered)
    }
}

fn prepare_batch_jobs(
    items: Vec<PhotoMasterJobInput>,
    default_options: &PhotoMasterOptions,
) -> Result<Vec<(ConversionJob, PhotoMasterOptions)>> {
    let mut seen = HashSet::new();
    let mut prepared = Vec::new();
    for item in items {
        let abs_path = std::path::absolute(&item.path)?;
        if crate::classify_category(&abs_path) != crate::FileCategory::Image {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported image file: {}",
                abs_path.display()
            )));
        }
        let key = if cfg!(any(windows, target_os = "macos")) {
            abs_path.to_string_lossy().to_lowercase()
        } else {
            abs_path.to_string_lossy().into_owned()
        };
        if !seen.insert(key) {
            continue;
        }
        let effective = match item.options {
            Some(override_opts) => {
                override_opts.validate()?;
                override_opts
            }
            None => default_options.clone(),
        };
        let output_dir = if effective.save_alongside_original {
            abs_path
                .parent()
                .ok_or_else(|| MelcoraError::InvalidInput("Source has no parent directory".into()))?
                .to_path_buf()
        } else {
            std::path::absolute(&effective.output_directory)?
        };
        let ext = resolve_output_extension(&effective.format, &abs_path);
        prepared.push((
            ConversionJob::create(abs_path, output_dir, &ext, None),
            effective,
        ));
    }
    Ok(prepared)
}

struct IndexedJobDeps {
    locator: Arc<dyn ToolLocator>,
    runner: Arc<dyn ProcessRunner>,
    heic_cache: Arc<OnceLock<bool>>,
    tracker: Arc<BatchProgressTracker>,
    callback: ProgressCallback<ConversionProgress>,
    token: CancellationToken,
    pause: Option<Arc<crate::process::PauseController>>,
}

async fn run_indexed_job(
    index: usize,
    total: usize,
    job: ConversionJob,
    effective: PhotoMasterOptions,
    deps: IndexedJobDeps,
) -> Result<(usize, ConversionResult)> {
    if let Some(ctrl) = &deps.pause {
        ctrl.wait_if_paused(&deps.token).await?;
    }
    let path = job.input_file_path.clone();
    let id = job.id;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    deps.tracker.report(
        index,
        ConversionProgress::new(id, &name, 0.0, 0, total),
        &path,
        false,
        &deps.callback,
    );

    let t = Arc::clone(&deps.tracker);
    let cb = Arc::clone(&deps.callback);
    let input_for_cb = path.clone();
    let inner: ProgressCallback<ConversionProgress> =
        Arc::new(move |ev| t.report(index, ev, &input_for_cb, false, &cb));

    let outcome = run_single_image_job(
        deps.locator.as_ref(),
        deps.runner.as_ref(),
        &deps.heic_cache,
        job,
        &effective,
        inner,
        deps.token,
    )
    .await;

    let result = match outcome {
        Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
        Err(error) => {
            error!(%error, file = %path.display(), "Photo Master job failed");
            ConversionResult::failure(id, error.to_string(), Duration::ZERO)
        }
        Ok(res) => res,
    }
    .with_input_path(&path);

    deps.tracker.report(
        index,
        ConversionProgress::new(id, name, 100.0, 0, total),
        &path,
        true,
        &deps.callback,
    );
    Ok((index, result))
}

async fn record_batch_statistics(
    statistics: Option<&Arc<StatisticsStore>>,
    results: &[ConversionResult],
) {
    let Some(stats) = statistics else {
        return;
    };
    let mut success_count = 0_i32;
    let mut failed_count = 0_i32;
    let mut processed_bytes = 0_u64;
    for res in results {
        if res.is_success {
            success_count = success_count.saturating_add(1);
            if let Some(path) = &res.input_file_path {
                match tokio::fs::metadata(path).await {
                    Ok(meta) => processed_bytes = processed_bytes.saturating_add(meta.len()),
                    Err(err) => {
                        warn!(%err, path = %path.display(), "Failed to read processed image size")
                    }
                }
            }
        } else {
            failed_count = failed_count.saturating_add(1);
        }
    }
    let store = Arc::clone(stats);
    match tokio::task::spawn_blocking(move || {
        store.record_operation_batch(
            StatsOperationKind::PhotoMaster,
            success_count,
            failed_count,
            processed_bytes,
            &[("Images", success_count)],
        )
    })
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(err)) => warn!(%err, "Failed to save Photo Master statistics"),
        Err(err) => warn!(%err, "Photo Master statistics worker failed"),
    }
}

async fn run_single_image_job(
    locator: &dyn ToolLocator,
    runner: &dyn ProcessRunner,
    heic_cache: &OnceLock<bool>,
    job: ConversionJob,
    options: &PhotoMasterOptions,
    on_progress: ProgressCallback<ConversionProgress>,
    token: CancellationToken,
) -> Result<ConversionResult> {
    if !job.input_file_path.is_file() {
        return Ok(ConversionResult::failure(
            job.id,
            format!("Source file not found: {}", job.input_file_path.display()),
            Duration::ZERO,
        ));
    }
    if let Err(err) = ensure_directory(&job.output_directory) {
        return Ok(ConversionResult::failure(
            job.id,
            err.to_string(),
            Duration::ZERO,
        ));
    }

    let started = Instant::now();
    let detected_crop = if options.crop_black_bars {
        crop::detect_black_bars(locator, runner, &job.input_file_path, &token).await?
    } else {
        None
    };

    let ext = resolve_output_extension(&options.format, &job.input_file_path);
    let candidate = build_output_path_with_suffix(
        &job.output_directory,
        &job.input_file_path,
        &ext,
        &options.suffix,
        options.overwrite,
    );
    let output_path = ensure_not_same_as_input(&job.input_file_path, candidate);
    let reservation = OutputReservation::acquire(output_path, options.overwrite)?;
    let committed_path = reservation.path().to_path_buf();

    if can_copy_untouched(options, &job.input_file_path, detected_crop) {
        return copy_untouched_output(&job, reservation, committed_path, started).await;
    }

    let Ok(magick_path) = locator.image_magick_path() else {
        return Ok(ConversionResult::failure(
            job.id,
            "ImageMagick not found. Check that the tools/imagemagick directory exists.",
            started.elapsed(),
        ));
    };

    let family = canonical_format_family(&ext);
    if matches!(family.as_str(), "HEIC" | "HEIF")
        && !check_heic_write_support(heic_cache, &magick_path, runner, &token).await?
    {
        return Ok(ConversionResult::failure(
            job.id,
            "Installed ImageMagick supports reading HEIC only (writing is unavailable). Choose WebP, JPEG, PNG, or AVIF.",
            started.elapsed(),
        ));
    }

    let file_name = job
        .input_file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image")
        .to_owned();
    let ctx = MagickJobContext {
        magick_path: &magick_path,
        runner,
        job: &job,
        file_name: &file_name,
        options,
        detected_crop,
        token,
        started,
        on_progress: &on_progress,
    };

    if options.compression_mode == "targetSize" {
        return run_target_size_encode(&ctx, reservation, &ext, &family).await;
    }

    let temp_path = build_temp_output_path(&committed_path);
    let mut temp_guard = TempFileGuard::new(temp_path.clone());
    let args = build_arguments(
        options,
        &job.input_file_path,
        &temp_path,
        &ext,
        detected_crop,
        true,
        MagickEncodeOverride::default(),
    );

    if let Some(failure) = run_magick_pass(&ctx, args, &temp_path, true).await? {
        return Ok(failure);
    }
    commit_guarded_output(
        &job,
        reservation,
        &mut temp_guard,
        &temp_path,
        committed_path,
        started,
    )
}

async fn copy_untouched_output(
    job: &ConversionJob,
    reservation: OutputReservation,
    committed_path: PathBuf,
    started: Instant,
) -> Result<ConversionResult> {
    let temp_path = build_temp_output_path(&committed_path);
    let mut temp_guard = TempFileGuard::new(temp_path.clone());
    if let Err(err) = tokio::fs::copy(&job.input_file_path, &temp_path).await {
        return Ok(ConversionResult::failure(
            job.id,
            format!("Failed to copy untouched image: {err}"),
            started.elapsed(),
        ));
    }
    commit_guarded_output(
        job,
        reservation,
        &mut temp_guard,
        &temp_path,
        committed_path,
        started,
    )
}

fn commit_guarded_output(
    job: &ConversionJob,
    reservation: OutputReservation,
    temp_guard: &mut TempFileGuard,
    temp_path: &Path,
    committed_path: PathBuf,
    started: Instant,
) -> Result<ConversionResult> {
    if let Err(err) = reservation.commit(temp_path) {
        return Ok(ConversionResult::failure(
            job.id,
            format!("Failed to save output image: {err}"),
            started.elapsed(),
        ));
    }
    let _ = temp_guard.disarm();
    Ok(ConversionResult::success(
        job.id,
        committed_path,
        started.elapsed(),
    ))
}

async fn promote_temp_file(
    src: &Path,
    src_guard: &mut TempFileGuard,
    dst: &Path,
) -> std::io::Result<()> {
    tokio::fs::rename(src, dst).await?;
    let _ = src_guard.disarm();
    Ok(())
}

async fn check_heic_write_support(
    cache: &OnceLock<bool>,
    magick_path: &Path,
    runner: &dyn ProcessRunner,
    token: &CancellationToken,
) -> Result<bool> {
    if let Some(&supported) = cache.get() {
        return Ok(supported);
    }
    let mut req = ProcessRequest::new(magick_path, vec!["-list".to_owned(), "format".to_owned()]);
    req.timeout = Some(HEIC_PROBE_TIMEOUT);
    match runner.run_structured(req, token.clone()).await {
        Ok(res) if res.is_success() => {
            let supported = parse_heic_write_support(&res.standard_output);
            let _ = cache.set(supported);
            Ok(supported)
        }
        Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
        _ => Ok(true),
    }
}

async fn run_target_size_encode(
    ctx: &MagickJobContext<'_>,
    reservation: OutputReservation,
    ext: &str,
    family: &str,
) -> Result<ConversionResult> {
    if matches!(family, "BMP" | "TGA" | "ICO") {
        return Ok(ConversionResult::failure(
            ctx.job.id,
            format!(
                "Target file size compression is not supported for uncompressed {family} format. Choose WebP, JPEG, AVIF, or PNG."
            ),
            ctx.started.elapsed(),
        ));
    }

    let committed_path = reservation.path().to_path_buf();
    let target_bytes = u64::from(ctx.options.target_size_kb) * 1024;
    let needs_prepare = ctx.detected_crop.is_some()
        || ctx.options.resize_mode != "none"
        || ctx.options.strip_metadata;

    let prepared_path = build_temp_output_path(&committed_path).with_extension("miff");
    let _prepared_guard = if needs_prepare {
        let guard = TempFileGuard::new(prepared_path.clone());
        let prep_args = build_prepare_arguments(
            ctx.options,
            &ctx.job.input_file_path,
            &prepared_path,
            ctx.detected_crop,
        );
        (ctx.on_progress)(ConversionProgress::new(
            ctx.job.id,
            ctx.file_name,
            12.0,
            0,
            1,
        ));
        if let Some(failure) = run_magick_pass(ctx, prep_args, &prepared_path, false).await? {
            return Ok(failure);
        }
        Some(guard)
    } else {
        None
    };

    let encode_source = if needs_prepare {
        prepared_path.as_path()
    } else {
        ctx.job.input_file_path.as_path()
    };
    let apply_geo = !needs_prepare;

    if family == "PNG" {
        return fit_png_target_size(
            ctx,
            encode_source,
            apply_geo,
            ext,
            target_bytes,
            reservation,
        )
        .await;
    }

    fit_lossy_target_size(
        ctx,
        encode_source,
        apply_geo,
        ext,
        target_bytes,
        reservation,
    )
    .await
}

async fn fit_lossy_target_size(
    ctx: &MagickJobContext<'_>,
    encode_source: &Path,
    apply_geo: bool,
    ext: &str,
    target_bytes: u64,
    reservation: OutputReservation,
) -> Result<ConversionResult> {
    let committed_path = reservation.path().to_path_buf();
    let min_q = ctx.options.min_quality.clamp(10, 90);
    let best_path = build_temp_output_path(&committed_path);
    let mut best_guard = TempFileGuard::new(best_path.clone());

    let probe_high = build_temp_output_path(&committed_path);
    let mut probe_high_guard = TempFileGuard::new(probe_high.clone());
    let high_args = build_arguments(
        ctx.options,
        encode_source,
        &probe_high,
        ext,
        ctx.detected_crop,
        apply_geo,
        MagickEncodeOverride {
            quality: Some(95),
            ..MagickEncodeOverride::default()
        },
    );
    if let Some(failure) = run_magick_pass(ctx, high_args, &probe_high, false).await? {
        return Ok(failure);
    }
    let high_size = tokio::fs::metadata(&probe_high)
        .await
        .map(|m| m.len())
        .unwrap_or(u64::MAX);
    (ctx.on_progress)(ConversionProgress::new(
        ctx.job.id,
        ctx.file_name,
        30.0,
        0,
        1,
    ));
    if let Err(err) = promote_temp_file(&probe_high, &mut probe_high_guard, &best_path).await {
        return Ok(ConversionResult::failure(
            ctx.job.id,
            format!("Failed to stage candidate image: {err}"),
            ctx.started.elapsed(),
        ));
    }

    if high_size > target_bytes {
        let mut low = min_q;
        let mut high = 94_u8;
        let mut smallest_size = high_size;
        let mut best_fits = false;

        for step in 1_u8..=7 {
            if low > high {
                break;
            }
            if ctx.token.is_cancelled() {
                return Err(MelcoraError::Cancelled);
            }
            let mid = low + (high - low) / 2;
            let candidate_path = build_temp_output_path(&committed_path);
            let mut candidate_guard = TempFileGuard::new(candidate_path.clone());
            let args = build_arguments(
                ctx.options,
                encode_source,
                &candidate_path,
                ext,
                ctx.detected_crop,
                apply_geo,
                MagickEncodeOverride {
                    quality: Some(mid),
                    ..MagickEncodeOverride::default()
                },
            );
            if let Some(failure) = run_magick_pass(ctx, args, &candidate_path, false).await? {
                return Ok(failure);
            }
            let size = tokio::fs::metadata(&candidate_path)
                .await
                .map(|m| m.len())
                .unwrap_or(u64::MAX);
            let pct = 30.0 + (f64::from(step) / 7.0) * 65.0;
            (ctx.on_progress)(ConversionProgress::new(
                ctx.job.id,
                ctx.file_name,
                pct,
                0,
                1,
            ));

            if size <= target_bytes {
                best_fits = true;
                if let Err(err) =
                    promote_temp_file(&candidate_path, &mut candidate_guard, &best_path).await
                {
                    return Ok(ConversionResult::failure(
                        ctx.job.id,
                        format!("Failed to stage candidate image: {err}"),
                        ctx.started.elapsed(),
                    ));
                }
                low = mid.saturating_add(1);
            } else {
                if !best_fits && size < smallest_size {
                    if let Err(err) =
                        promote_temp_file(&candidate_path, &mut candidate_guard, &best_path).await
                    {
                        return Ok(ConversionResult::failure(
                            ctx.job.id,
                            format!("Failed to stage candidate image: {err}"),
                            ctx.started.elapsed(),
                        ));
                    }
                    smallest_size = size;
                }
                if mid <= low {
                    break;
                }
                high = mid - 1;
            }
        }
    }

    if !is_nonempty_file(&best_path) {
        return Ok(ConversionResult::failure(
            ctx.job.id,
            "Failed to produce target-size image output",
            ctx.started.elapsed(),
        ));
    }
    commit_guarded_output(
        ctx.job,
        reservation,
        &mut best_guard,
        &best_path,
        committed_path,
        ctx.started,
    )
}

async fn fit_png_target_size(
    ctx: &MagickJobContext<'_>,
    encode_source: &Path,
    apply_geo: bool,
    ext: &str,
    target_bytes: u64,
    reservation: OutputReservation,
) -> Result<ConversionResult> {
    let committed_path = reservation.path().to_path_buf();
    let best_path = build_temp_output_path(&committed_path);
    let mut best_guard = TempFileGuard::new(best_path.clone());

    let args = build_arguments(
        ctx.options,
        encode_source,
        &best_path,
        ext,
        ctx.detected_crop,
        apply_geo,
        MagickEncodeOverride {
            png_max_zlib: true,
            ..MagickEncodeOverride::default()
        },
    );
    if let Some(failure) = run_magick_pass(ctx, args, &best_path, false).await? {
        return Ok(failure);
    }

    let mut current_size = tokio::fs::metadata(&best_path)
        .await
        .map(|m| m.len())
        .unwrap_or(u64::MAX);
    (ctx.on_progress)(ConversionProgress::new(
        ctx.job.id,
        ctx.file_name,
        40.0,
        0,
        1,
    ));

    if current_size > target_bytes {
        for (idx, &colors) in PNG_QUANTIZE_PALETTES.iter().enumerate() {
            if ctx.token.is_cancelled() {
                return Err(MelcoraError::Cancelled);
            }
            let cand = build_temp_output_path(&committed_path);
            let mut cand_guard = TempFileGuard::new(cand.clone());
            let q_args = build_arguments(
                ctx.options,
                encode_source,
                &cand,
                ext,
                ctx.detected_crop,
                apply_geo,
                MagickEncodeOverride {
                    png_colors: Some(colors),
                    png_max_zlib: true,
                    ..MagickEncodeOverride::default()
                },
            );
            if let Some(failure) = run_magick_pass(ctx, q_args, &cand, false).await? {
                return Ok(failure);
            }
            let size = tokio::fs::metadata(&cand)
                .await
                .map(|m| m.len())
                .unwrap_or(u64::MAX);
            if size < current_size {
                if let Err(err) = promote_temp_file(&cand, &mut cand_guard, &best_path).await {
                    return Ok(ConversionResult::failure(
                        ctx.job.id,
                        format!("Failed to stage PNG candidate: {err}"),
                        ctx.started.elapsed(),
                    ));
                }
                current_size = size;
            }
            let pct = 45.0 + ((idx + 1) as f64 / PNG_QUANTIZE_PALETTES.len() as f64) * 50.0;
            (ctx.on_progress)(ConversionProgress::new(
                ctx.job.id,
                ctx.file_name,
                pct,
                0,
                1,
            ));
            if current_size <= target_bytes {
                break;
            }
        }
    }

    commit_guarded_output(
        ctx.job,
        reservation,
        &mut best_guard,
        &best_path,
        committed_path,
        ctx.started,
    )
}

async fn run_magick_pass(
    ctx: &MagickJobContext<'_>,
    args: Vec<String>,
    expected_output: &Path,
    stream_progress: bool,
) -> Result<Option<ConversionResult>> {
    let mut req = ProcessRequest::new(ctx.magick_path, args);
    req.timeout = Some(ENCODING_TIMEOUT);

    let output_cb = stream_progress.then(|| {
        let last_percent = Arc::new(Mutex::new(-1.0_f64));
        let job_id = ctx.job.id;
        let cb_name = ctx.file_name.to_owned();
        let cb = Arc::clone(ctx.on_progress);
        Arc::new(move |line: &str| {
            let Some(percent) = parse_magick_progress(line) else {
                return;
            };
            if let Ok(mut guard) = last_percent.lock() {
                if percent <= *guard {
                    return;
                }
                *guard = percent;
            }
            cb(ConversionProgress::new(
                job_id,
                cb_name.clone(),
                percent,
                0,
                1,
            ));
        }) as crate::OutputCallback
    });

    let run_result = ctx.runner.run(req, ctx.token.clone(), output_cb).await;
    let output = match run_result {
        Ok(out) => out,
        Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
        Err(MelcoraError::Timeout { timeout_secs, .. }) => {
            return Ok(Some(ConversionResult::failure(
                ctx.job.id,
                format!("Image processing timed out after {timeout_secs} s."),
                ctx.started.elapsed(),
            )));
        }
        Err(err) => {
            return Ok(Some(ConversionResult::failure(
                ctx.job.id,
                err.to_string(),
                ctx.started.elapsed(),
            )));
        }
    };

    if !output.is_success() {
        return Ok(Some(ConversionResult::failure(
            ctx.job.id,
            format!(
                "ImageMagick exited with code {}: {}",
                output.exit_code,
                truncate_text(&output.standard_error, 2000)
            ),
            ctx.started.elapsed(),
        )));
    }

    if !is_nonempty_file(expected_output) {
        return Ok(Some(ConversionResult::failure(
            ctx.job.id,
            "ImageMagick exited without error, but the output file was not created.",
            ctx.started.elapsed(),
        )));
    }

    Ok(None)
}
