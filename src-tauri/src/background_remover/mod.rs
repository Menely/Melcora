//! Background Remover service powered by batch `rembg p` and optional `magick` compositing.

pub mod models;
pub mod options;

pub use models::{
    BgModelInfo, BgModelManager, BgModelProgress, MODEL_CATALOG, allowed_model_url,
    model_file_path, models_directory,
};
pub use options::{
    BackgroundRemoverOptions, build_magick_compose_args, build_rembg_args,
    needs_magick_postprocess, parse_hex_rgb, resolve_output_extension,
};

use crate::portable::output_path::{
    OutputReservation, TempFileGuard, build_output_path_with_suffix, build_temp_output_path,
    ensure_directory, ensure_not_same_as_input, ensure_rooted, is_nonempty_file,
};
use crate::process::current_pause_controller;
use crate::{
    AppPaths, ConversionJob, ConversionProgress, ConversionResult, FileCategory, MelcoraError,
    ProcessRequest, ProcessRunner, ProgressCallback, Result, StatisticsStore, StatsOperationKind,
    ToolLocator, classify_category,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use uuid::Uuid;

const BATCH_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const MAGICK_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const WATCH_POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Stateless batch orchestration service for removing image backgrounds via `rembg p`.
pub struct BackgroundRemoverService {
    locator: Arc<dyn ToolLocator>,
    runner: Arc<dyn ProcessRunner>,
    app_paths: Arc<dyn AppPaths>,
    models: Arc<BgModelManager>,
    statistics: Option<Arc<StatisticsStore>>,
}

struct StagedJob {
    job: ConversionJob,
    file_name: String,
    expected_cutout: PathBuf,
    reservation: OutputReservation,
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if !self.0.exists() {
            return;
        }
        if std::fs::remove_dir_all(&self.0).is_ok() {
            return;
        }
        let path = self.0.clone();
        if let Err(err) = std::thread::Builder::new()
            .name("melcora-bg-temp-cleanup".to_owned())
            .spawn(move || {
                for _ in 0..30 {
                    match std::fs::remove_dir_all(&path) {
                        Ok(()) => return,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                        Err(_) => std::thread::sleep(Duration::from_millis(50)),
                    }
                }
                warn!(path = %path.display(), "Background Remover temp directory is still busy");
            })
        {
            warn!(error = %err, "Failed to spawn retry cleanup for Background Remover temp directory");
        }
    }
}

impl BackgroundRemoverService {
    /// Creates a Background Remover service with injectable dependencies.
    #[must_use]
    pub fn new(
        locator: Arc<dyn ToolLocator>,
        runner: Arc<dyn ProcessRunner>,
        app_paths: Arc<dyn AppPaths>,
        models: Arc<BgModelManager>,
        statistics: Option<Arc<StatisticsStore>>,
    ) -> Self {
        Self {
            locator,
            runner,
            app_paths,
            models,
            statistics,
        }
    }

    /// Executes batch background removal using a single `rembg p` invocation per queue run.
    pub async fn remove_backgrounds(
        &self,
        inputs: Vec<PathBuf>,
        mut options: BackgroundRemoverOptions,
        on_progress: ProgressCallback<ConversionProgress>,
        token: CancellationToken,
    ) -> Result<Vec<ConversionResult>> {
        options.validate()?;
        if inputs.is_empty() || inputs.len() > 1000 {
            return Err(MelcoraError::InvalidInput(
                "Select between 1 and 1000 image files".to_owned(),
            ));
        }

        let unique_inputs = deduplicate_image_inputs(inputs)?;
        if unique_inputs.is_empty() {
            return Err(MelcoraError::InvalidInput(
                "No supported image files found in the queue".to_owned(),
            ));
        }

        let rembg_path = self.locator.rembg_path()?;
        self.models.ensure_model_installed(&options.model)?;
        let need_magick = needs_magick_postprocess(&options);
        let magick_path = if need_magick {
            Some(self.locator.image_magick_path()?)
        } else {
            None
        };
        if options.output_mode == "customImage" {
            options.bg_image_path = ensure_rooted(Path::new(options.bg_image_path.trim()));
        }

        let batch_root = self
            .app_paths
            .temp_directory()
            .join(format!("bg-remover-{}", Uuid::new_v4().simple()));
        let staged_in = batch_root.join("in");
        let staged_out = batch_root.join("out");
        tokio::fs::create_dir_all(&staged_in).await?;
        tokio::fs::create_dir_all(&staged_out).await?;
        let _temp_guard = TempDirGuard(batch_root);

        let ext = resolve_output_extension(&options.format);
        let staged_jobs = stage_inputs(unique_inputs, &staged_in, &staged_out, &options, ext)?;
        let total = staged_jobs.len();

        if let Some(first) = staged_jobs.first() {
            on_progress(
                ConversionProgress::new(first.job.id, &first.file_name, 0.0, 0, total)
                    .with_context(&first.job.input_file_path, 0.0),
            );
        }

        let started = Instant::now();
        let rembg_max_pct = if need_magick { 75.0 } else { 85.0 };
        let ctx = RembgBatchContext {
            runner: self.runner.as_ref(),
            rembg_path: &rembg_path,
            models_dir: &self.models.directory(),
            options: &options,
            staged_in: &staged_in,
            staged_out: &staged_out,
            staged_jobs: &staged_jobs,
            max_progress_pct: rembg_max_pct,
            on_progress: &on_progress,
            token: &token,
        };
        let rembg_diagnostics = run_rembg_batch(&ctx).await?;

        let finalize_ctx = FinalizeContext {
            runner: self.runner.as_ref(),
            magick_path: magick_path.as_deref(),
            options: &options,
            base_progress_pct: rembg_max_pct,
            rembg_diagnostics: &rembg_diagnostics,
            started,
            on_progress: &on_progress,
            token: &token,
        };
        let results = finalize_staged_outputs(&finalize_ctx, staged_jobs).await?;

        record_batch_statistics(self.statistics.as_ref(), &results).await;
        Ok(results)
    }
}

fn deduplicate_image_inputs(inputs: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in inputs {
        let abs = std::path::absolute(&path)?;
        if classify_category(&abs) != FileCategory::Image {
            return Err(MelcoraError::InvalidInput(format!(
                "Unsupported image file: {}",
                abs.display()
            )));
        }
        let key = if cfg!(any(windows, target_os = "macos")) {
            abs.to_string_lossy().to_lowercase()
        } else {
            abs.to_string_lossy().into_owned()
        };
        if seen.insert(key) {
            out.push(abs);
        }
    }
    Ok(out)
}

fn stage_inputs(
    inputs: Vec<PathBuf>,
    staged_in: &Path,
    staged_out: &Path,
    options: &BackgroundRemoverOptions,
    output_ext: &str,
) -> Result<Vec<StagedJob>> {
    let mut jobs = Vec::with_capacity(inputs.len());
    for (index, abs_path) in inputs.into_iter().enumerate() {
        if !abs_path.is_file() {
            return Err(MelcoraError::InvalidInput(format!(
                "Source file not found: {}",
                abs_path.display()
            )));
        }
        let input_ext = abs_path
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "png".to_owned());
        let stem = format!("{index:06}");
        let staged_file = staged_in.join(format!("{stem}.{input_ext}"));
        if let Err(err) = std::fs::hard_link(&abs_path, &staged_file) {
            tracing::debug!(
                error = %err,
                source = %abs_path.display(),
                "Hard link unavailable for staging; copying image instead"
            );
            std::fs::copy(&abs_path, &staged_file)?;
        }

        let output_dir = if options.save_alongside_original {
            abs_path
                .parent()
                .ok_or_else(|| MelcoraError::InvalidInput("Source has no parent directory".into()))?
                .to_path_buf()
        } else {
            std::path::absolute(&options.output_directory)?
        };
        ensure_directory(&output_dir)?;

        let candidate = build_output_path_with_suffix(
            &output_dir,
            &abs_path,
            output_ext,
            &options.suffix,
            options.overwrite,
        );
        let final_path = ensure_not_same_as_input(&abs_path, candidate);
        let reservation = OutputReservation::acquire(final_path, options.overwrite)?;
        let file_name = abs_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_owned();
        let job = ConversionJob::create(abs_path, output_dir, output_ext, None);
        jobs.push(StagedJob {
            job,
            file_name,
            expected_cutout: staged_out.join(format!("{stem}.png")),
            reservation,
        });
    }
    Ok(jobs)
}

struct RembgBatchContext<'a> {
    runner: &'a dyn ProcessRunner,
    rembg_path: &'a Path,
    models_dir: &'a Path,
    options: &'a BackgroundRemoverOptions,
    staged_in: &'a Path,
    staged_out: &'a Path,
    staged_jobs: &'a [StagedJob],
    max_progress_pct: f64,
    on_progress: &'a ProgressCallback<ConversionProgress>,
    token: &'a CancellationToken,
}

/// Owns the output polling task so aborting the outer future never detaches it.
struct WatcherTask(tokio::task::JoinHandle<()>);

impl Drop for WatcherTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn run_rembg_batch(ctx: &RembgBatchContext<'_>) -> Result<String> {
    let args = build_rembg_args(ctx.options, ctx.staged_in, ctx.staged_out)?;
    let mut request = ProcessRequest::new(ctx.rembg_path.to_path_buf(), args);
    request.timeout = Some(BATCH_TIMEOUT);
    // Point U2NET_HOME to the flat models/background-remover/ directory so both
    // legacy and v2 rembg resolve <id>.onnx without silent downloads into ~/.u2net.
    request
        .environment_variables
        .insert("U2NET_HOME".to_owned(), ensure_rooted(ctx.models_dir));
    request
        .environment_variables
        .insert("MODEL_CHECKSUM_DISABLED".to_owned(), "1".to_owned());
    request
        .environment_variables
        .insert("PYTHONUTF8".to_owned(), "1".to_owned());
    request
        .environment_variables
        .insert("PYTHONIOENCODING".to_owned(), "utf-8".to_owned());

    let watch_stop = CancellationToken::new();
    let mut watcher = spawn_output_watcher(
        ctx.staged_jobs,
        ctx.max_progress_pct,
        ctx.on_progress,
        watch_stop.clone(),
        ctx.token.clone(),
    );
    info!(
        model = %ctx.options.model,
        mode = %ctx.options.output_mode,
        count = ctx.staged_jobs.len(),
        "Starting rembg batch processing"
    );

    let output = ctx.runner.run(request, ctx.token.clone(), None).await;
    watch_stop.cancel();
    let _ = (&mut watcher.0).await;

    let output = output?;
    let diagnostics = format_rembg_diagnostics(&output.standard_output, &output.standard_error);
    if !output.is_success() {
        error!(exit_code = output.exit_code, details = %diagnostics, "rembg batch failed");
        return Err(MelcoraError::ProcessFailed {
            executable: ctx.rembg_path.display().to_string(),
            exit_code: Some(output.exit_code),
            message: diagnostics,
        });
    }
    Ok(diagnostics)
}

fn format_rembg_diagnostics(stdout: &str, stderr: &str) -> String {
    let stderr_trim = stderr.trim();
    let stdout_trim = stdout.trim();
    let combined = match (stderr_trim.is_empty(), stdout_trim.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stderr_trim.to_owned(),
        (true, false) => stdout_trim.to_owned(),
        (false, false) => format!("{stderr_trim}\n{stdout_trim}"),
    };
    crate::portable::output_path::truncate_text(&combined, 600)
}

fn spawn_output_watcher(
    staged_jobs: &[StagedJob],
    max_rembg_pct: f64,
    on_progress: &ProgressCallback<ConversionProgress>,
    stop: CancellationToken,
    cancel: CancellationToken,
) -> WatcherTask {
    let entries: Vec<(uuid::Uuid, String, PathBuf, PathBuf)> = staged_jobs
        .iter()
        .map(|j| {
            (
                j.job.id,
                j.file_name.clone(),
                j.job.input_file_path.clone(),
                j.expected_cutout.clone(),
            )
        })
        .collect();
    let callback = Arc::clone(on_progress);
    let total = entries.len();
    WatcherTask(tokio::spawn(async move {
        let mut seen = vec![false; total];
        let mut done_count = 0_usize;
        loop {
            tokio::select! {
                biased;
                () = stop.cancelled() => break,
                () = cancel.cancelled() => break,
                () = tokio::time::sleep(WATCH_POLL_INTERVAL) => {}
            }
            for (idx, (id, name, input_path, cutout_path)) in entries.iter().enumerate() {
                if !seen[idx] && is_nonempty_file(cutout_path) {
                    seen[idx] = true;
                    done_count = done_count.saturating_add(1);
                    let overall = if total > 0 {
                        (done_count as f64 / total as f64) * max_rembg_pct
                    } else {
                        max_rembg_pct
                    };
                    // Report sub-100% per file until post-processing and atomic commit finish.
                    callback(
                        ConversionProgress::new(*id, name, max_rembg_pct, done_count, total)
                            .with_context(input_path, overall),
                    );
                }
            }
        }
    }))
}

struct FinalizeContext<'a> {
    runner: &'a dyn ProcessRunner,
    magick_path: Option<&'a Path>,
    options: &'a BackgroundRemoverOptions,
    base_progress_pct: f64,
    rembg_diagnostics: &'a str,
    started: Instant,
    on_progress: &'a ProgressCallback<ConversionProgress>,
    token: &'a CancellationToken,
}

async fn finalize_staged_outputs(
    ctx: &FinalizeContext<'_>,
    staged_jobs: Vec<StagedJob>,
) -> Result<Vec<ConversionResult>> {
    let total = staged_jobs.len();
    let pause = current_pause_controller();
    let mut results = Vec::with_capacity(total);
    let remaining_pct = (100.0 - ctx.base_progress_pct).max(0.0);

    for (idx, staged) in staged_jobs.into_iter().enumerate() {
        if let Some(ctrl) = &pause {
            ctrl.wait_if_paused(ctx.token).await?;
        }
        if ctx.token.is_cancelled() {
            return Err(MelcoraError::Cancelled);
        }

        let job_id = staged.job.id;
        let input_path = staged.job.input_file_path.clone();
        let outcome = if !is_nonempty_file(&staged.expected_cutout) {
            let reason = if ctx.rembg_diagnostics.is_empty() {
                format!(
                    "rembg did not produce an output image for {}",
                    staged.file_name
                )
            } else {
                warn!(
                    file = %staged.file_name,
                    diagnostics = %ctx.rembg_diagnostics,
                    "rembg exited 0 without producing output image"
                );
                format!(
                    "rembg did not produce an output image for {}: {}",
                    staged.file_name, ctx.rembg_diagnostics
                )
            };
            ConversionResult::failure(job_id, reason, ctx.started.elapsed())
        } else if let Some(magick) = ctx.magick_path {
            compose_and_commit(
                ctx.runner,
                magick,
                ctx.options,
                &staged,
                ctx.started,
                ctx.token,
            )
            .await?
        } else {
            match staged.reservation.commit(&staged.expected_cutout) {
                Ok(()) => ConversionResult::success(
                    job_id,
                    staged.reservation.path().display().to_string(),
                    ctx.started.elapsed(),
                ),
                Err(err) => {
                    ConversionResult::failure(job_id, err.to_string(), ctx.started.elapsed())
                }
            }
        }
        .with_input_path(&input_path);

        results.push(outcome);
        let done = idx + 1;
        let overall = if total > 0 {
            ctx.base_progress_pct + (done as f64 / total as f64) * remaining_pct
        } else {
            100.0
        };
        (ctx.on_progress)(
            ConversionProgress::new(job_id, &staged.file_name, 100.0, done, total)
                .with_context(&input_path, overall),
        );
    }

    Ok(results)
}

async fn compose_and_commit(
    runner: &dyn ProcessRunner,
    magick_path: &Path,
    options: &BackgroundRemoverOptions,
    staged: &StagedJob,
    started: Instant,
    token: &CancellationToken,
) -> Result<ConversionResult> {
    let cutout_size = if matches!(options.output_mode.as_str(), "customImage" | "blur") {
        Some(probe_cutout_size(runner, magick_path, &staged.expected_cutout, token).await?)
    } else {
        None
    };

    let temp_output = build_temp_output_path(staged.reservation.path());
    let mut temp_guard = TempFileGuard::new(temp_output.clone());
    let args = build_magick_compose_args(
        options,
        &staged.job.input_file_path,
        &staged.expected_cutout,
        &temp_output,
        cutout_size,
    )?;
    let mut request = ProcessRequest::new(magick_path.to_path_buf(), args);
    request.timeout = Some(MAGICK_TIMEOUT);
    let output = runner.run(request, token.clone(), None).await?;
    if !output.is_success() || !is_nonempty_file(&temp_output) {
        return Ok(ConversionResult::failure(
            staged.job.id,
            if output.standard_error.trim().is_empty() {
                "ImageMagick failed to compose output image".to_owned()
            } else {
                output.standard_error.trim().to_owned()
            },
            started.elapsed(),
        ));
    }

    match staged.reservation.commit(&temp_output) {
        Ok(()) => {
            temp_guard.disarm();
            Ok(ConversionResult::success(
                staged.job.id,
                staged.reservation.path().display().to_string(),
                started.elapsed(),
            ))
        }
        Err(err) => Ok(ConversionResult::failure(
            staged.job.id,
            err.to_string(),
            started.elapsed(),
        )),
    }
}

async fn probe_cutout_size(
    runner: &dyn ProcessRunner,
    magick_path: &Path,
    cutout_path: &Path,
    token: &CancellationToken,
) -> Result<(u32, u32)> {
    let mut request = ProcessRequest::new(
        magick_path.to_path_buf(),
        vec![
            ensure_rooted(cutout_path),
            "-format".to_owned(),
            "%wx%h".to_owned(),
            "info:".to_owned(),
        ],
    );
    request.timeout = Some(Duration::from_secs(30));
    let output = runner.run(request, token.clone(), None).await?;
    if !output.is_success() {
        return Err(MelcoraError::ProcessFailed {
            executable: magick_path.display().to_string(),
            exit_code: Some(output.exit_code),
            message: output.standard_error,
        });
    }
    parse_dimensions(&output.standard_output)
}

fn parse_dimensions(text: &str) -> Result<(u32, u32)> {
    let trimmed = text.trim();
    let (w, h) = trimmed.split_once('x').ok_or_else(|| {
        MelcoraError::InvalidInput(format!(
            "Unexpected ImageMagick dimension output: '{trimmed}'"
        ))
    })?;
    let width: u32 = w
        .trim()
        .parse()
        .map_err(|_| MelcoraError::InvalidInput(format!("Invalid width in '{trimmed}'")))?;
    let height: u32 = h
        .trim()
        .parse()
        .map_err(|_| MelcoraError::InvalidInput(format!("Invalid height in '{trimmed}'")))?;
    if width == 0 || height == 0 {
        return Err(MelcoraError::InvalidInput(format!(
            "Image dimensions must be positive: '{trimmed}'"
        )));
    }
    Ok((width, height))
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
                        warn!(%err, path = %path.display(), "Failed to read processed image size");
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
            StatsOperationKind::BackgroundRemover,
            success_count,
            failed_count,
            processed_bytes,
            &[("Images", success_count)],
        )
    })
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(err)) => warn!(%err, "Failed to save Background Remover statistics"),
        Err(err) => warn!(%err, "Background Remover statistics worker failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PortablePaths, process::ProcessOutput};
    use async_trait::async_trait;
    use std::sync::Mutex;

    struct MockLocator {
        rembg: PathBuf,
        magick: PathBuf,
    }

    impl ToolLocator for MockLocator {
        fn ffmpeg_path(&self) -> Result<PathBuf> {
            Err(MelcoraError::BinaryNotFound {
                tool: "ffmpeg".into(),
                details: String::new(),
            })
        }
        fn ffprobe_path(&self) -> Result<PathBuf> {
            Err(MelcoraError::BinaryNotFound {
                tool: "ffprobe".into(),
                details: String::new(),
            })
        }
        fn qaac_path(&self) -> Result<PathBuf> {
            Err(MelcoraError::BinaryNotFound {
                tool: "qaac64".into(),
                details: String::new(),
            })
        }
        fn refalac_path(&self) -> Result<PathBuf> {
            Err(MelcoraError::BinaryNotFound {
                tool: "refalac64".into(),
                details: String::new(),
            })
        }
        fn mkvmerge_path(&self) -> Result<PathBuf> {
            Err(MelcoraError::BinaryNotFound {
                tool: "mkvmerge".into(),
                details: String::new(),
            })
        }
        fn image_magick_path(&self) -> Result<PathBuf> {
            Ok(self.magick.clone())
        }
        fn libre_office_path(&self) -> Result<PathBuf> {
            Err(MelcoraError::BinaryNotFound {
                tool: "soffice".into(),
                details: String::new(),
            })
        }
        fn ytdlp_path(&self) -> Result<PathBuf> {
            Err(MelcoraError::BinaryNotFound {
                tool: "yt-dlp".into(),
                details: String::new(),
            })
        }
        fn deno_path(&self) -> Result<PathBuf> {
            Err(MelcoraError::BinaryNotFound {
                tool: "deno".into(),
                details: String::new(),
            })
        }
        fn rembg_path(&self) -> Result<PathBuf> {
            Ok(self.rembg.clone())
        }
    }

    struct MockRembgRunner {
        calls: Mutex<Vec<ProcessRequest>>,
    }

    #[async_trait]
    impl ProcessRunner for MockRembgRunner {
        async fn run(
            &self,
            request: ProcessRequest,
            _token: CancellationToken,
            _on_output: Option<crate::process::OutputCallback>,
        ) -> Result<ProcessOutput> {
            let args = request.arguments.clone();
            self.calls
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(request);
            let out_dir = PathBuf::from(&args[args.len() - 1]);
            let in_dir = PathBuf::from(&args[args.len() - 2]);
            for entry in std::fs::read_dir(in_dir)? {
                let entry = entry?;
                let stem = entry
                    .path()
                    .file_stem()
                    .map(|s| s.to_owned())
                    .unwrap_or_default();
                let mut name = stem;
                name.push(".png");
                std::fs::write(out_dir.join(name), b"PNG_CUTOUT_DATA")?;
            }
            Ok(ProcessOutput {
                exit_code: 0,
                standard_output: String::new(),
                standard_error: String::new(),
                is_output_truncated: false,
            })
        }
    }

    #[tokio::test]
    async fn duplicate_stems_in_different_folders_do_not_collide()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let dir_a = tmp.path().join("a");
        let dir_b = tmp.path().join("b");
        let out_dir = tmp.path().join("out");
        std::fs::create_dir_all(&dir_a)?;
        std::fs::create_dir_all(&dir_b)?;
        let file_a = dir_a.join("photo.png");
        let file_b = dir_b.join("photo.png");
        std::fs::write(&file_a, b"A")?;
        std::fs::write(&file_b, b"B")?;

        let app_paths: Arc<dyn AppPaths> = Arc::new(PortablePaths::from_base_dir(tmp.path()));
        let models = Arc::new(BgModelManager::new(Arc::clone(&app_paths)));
        std::fs::create_dir_all(models.directory())?;
        std::fs::write(
            models.directory().join("u2netp.onnx"),
            vec![1_u8; 2 * 1024 * 1024],
        )?;

        let runner = Arc::new(MockRembgRunner {
            calls: Mutex::new(Vec::new()),
        });
        let locator: Arc<dyn ToolLocator> = Arc::new(MockLocator {
            rembg: tmp.path().join("rembg"),
            magick: tmp.path().join("magick"),
        });
        let service = BackgroundRemoverService::new(
            locator,
            runner.clone(),
            Arc::clone(&app_paths),
            Arc::clone(&models),
            None,
        );

        let opts = BackgroundRemoverOptions {
            model: "u2netp".to_owned(),
            output_directory: out_dir.display().to_string(),
            ..Default::default()
        };
        let results = service
            .remove_backgrounds(
                vec![file_a, file_b],
                opts,
                Arc::new(|_| {}),
                CancellationToken::new(),
            )
            .await?;

        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.is_success));
        assert_ne!(results[0].output_file_path, results[1].output_file_path);
        let calls = runner.calls.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls[0].environment_variables.get("U2NET_HOME"),
            Some(&ensure_rooted(&models.directory()))
        );
        assert_eq!(
            calls[0]
                .environment_variables
                .get("MODEL_CHECKSUM_DISABLED"),
            Some(&"1".to_owned())
        );
        Ok(())
    }

    #[tokio::test]
    async fn missing_model_fails_before_spawning_rembg()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let src = tmp.path().join("sample.png");
        std::fs::write(&src, b"A")?;
        let app_paths: Arc<dyn AppPaths> = Arc::new(PortablePaths::from_base_dir(tmp.path()));
        let models = Arc::new(BgModelManager::new(Arc::clone(&app_paths)));
        let runner = Arc::new(MockRembgRunner {
            calls: Mutex::new(Vec::new()),
        });
        let locator: Arc<dyn ToolLocator> = Arc::new(MockLocator {
            rembg: tmp.path().join("rembg"),
            magick: tmp.path().join("magick"),
        });
        let service = BackgroundRemoverService::new(
            locator,
            runner.clone(),
            Arc::clone(&app_paths),
            models,
            None,
        );
        let opts = BackgroundRemoverOptions {
            model: "u2net".to_owned(),
            output_directory: tmp.path().join("out").display().to_string(),
            ..Default::default()
        };
        let res = service
            .remove_backgrounds(vec![src], opts, Arc::new(|_| {}), CancellationToken::new())
            .await;
        assert!(res.is_err());
        assert!(
            runner
                .calls
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .is_empty()
        );
        Ok(())
    }

    struct SilentFailureRunner;

    #[async_trait]
    impl ProcessRunner for SilentFailureRunner {
        async fn run(
            &self,
            _request: ProcessRequest,
            _token: CancellationToken,
            _on_output: Option<crate::process::OutputCallback>,
        ) -> Result<ProcessOutput> {
            Ok(ProcessOutput {
                exit_code: 0,
                standard_output: "cannot identify image file".to_owned(),
                standard_error: String::new(),
                is_output_truncated: false,
            })
        }
    }

    #[tokio::test]
    async fn missing_cutout_surfaces_rembg_stdout_diagnostics_and_progress_stays_monotonic()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let src = tmp.path().join("broken.png");
        std::fs::write(&src, b"NOT_AN_IMAGE")?;
        let app_paths: Arc<dyn AppPaths> = Arc::new(PortablePaths::from_base_dir(tmp.path()));
        let models = Arc::new(BgModelManager::new(Arc::clone(&app_paths)));
        std::fs::create_dir_all(models.directory())?;
        std::fs::write(
            models.directory().join("u2netp.onnx"),
            vec![1_u8; 2 * 1024 * 1024],
        )?;
        let locator: Arc<dyn ToolLocator> = Arc::new(MockLocator {
            rembg: tmp.path().join("rembg"),
            magick: tmp.path().join("magick"),
        });
        let service = BackgroundRemoverService::new(
            locator,
            Arc::new(SilentFailureRunner),
            Arc::clone(&app_paths),
            models,
            None,
        );
        let events = Arc::new(Mutex::new(Vec::<f64>::new()));
        let seen = Arc::clone(&events);
        let opts = BackgroundRemoverOptions {
            model: "u2netp".to_owned(),
            output_directory: tmp.path().join("out").display().to_string(),
            ..Default::default()
        };
        let results = service
            .remove_backgrounds(
                vec![src],
                opts,
                Arc::new(move |ev| {
                    seen.lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .push(ev.overall_percent.unwrap_or(0.0));
                }),
                CancellationToken::new(),
            )
            .await?;

        assert_eq!(results.len(), 1);
        assert!(!results[0].is_success);
        assert!(
            results[0]
                .error_message
                .as_deref()
                .is_some_and(|msg| msg.contains("cannot identify image file"))
        );
        let percents = events.lock().unwrap_or_else(|p| p.into_inner());
        for pair in percents.windows(2) {
            assert!(
                pair[1] >= pair[0],
                "Progress went backwards: {} -> {}",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(percents.last().copied(), Some(100.0));
        Ok(())
    }
}
