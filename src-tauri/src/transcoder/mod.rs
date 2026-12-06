//! Batch video transcoding built on the shared process and publication infrastructure.
mod crop;
mod options;
pub use crop::{CropRect, compute_sample_offsets, parse_cropdetect_output};
pub use options::{TranscodeOptions, build_arguments, build_arguments_with_crop};

use crate::encoders::BatchProgressTracker;
use crate::ffmpeg::runner_base::run_ffmpeg_job;
use crate::portable::output_path::build_output_path_with_suffix;
use crate::process::{current_pause_controller, with_pause_controller};
use crate::{
    ConversionJob, ConversionProgress, ConversionResult, MelcoraError, ProcessRunner,
    ProgressCallback, Result, StatisticsStore, StatsOperationKind, ToolLocator,
};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

/// Stateless service for validated, bounded video batch processing.
pub struct Transcoder {
    locator: Arc<dyn ToolLocator>,
    runner: Arc<dyn ProcessRunner>,
    statistics: Option<Arc<StatisticsStore>>,
}
impl Transcoder {
    /// Constructs a service using injectable process and tool dependencies.
    pub fn new(
        locator: Arc<dyn ToolLocator>,
        runner: Arc<dyn ProcessRunner>,
        statistics: Option<Arc<StatisticsStore>>,
    ) -> Self {
        Self {
            locator,
            runner,
            statistics,
        }
    }

    /// Executes the queue, preserving input order and draining child jobs on cancellation.
    /// Cancellation returns completed results if any; unfinished files are omitted.
    pub async fn execute(
        &self,
        files: Vec<PathBuf>,
        mut options: TranscodeOptions,
        on_progress: ProgressCallback<ConversionProgress>,
        token: CancellationToken,
    ) -> Result<Vec<ConversionResult>> {
        options.validate()?;
        if options.accelerator == "vaapi" {
            if !cfg!(target_os = "linux") {
                return Err(MelcoraError::InvalidInput(
                    "VAAPI is available only on Linux".into(),
                ));
            }
            let selected = options.vaapi_device.take();
            options.vaapi_device = Some(
                tokio::task::spawn_blocking(move || {
                    if let Some(path) = selected {
                        let path = std::path::absolute(path)?;
                        std::fs::OpenOptions::new()
                            .read(true)
                            .write(true)
                            .open(&path)?;
                        Ok(path)
                    } else {
                        options::detect_vaapi_device(std::path::Path::new("/dev/dri"))
                    }
                })
                .await
                .map_err(|error| {
                    MelcoraError::InvalidInput(format!("VAAPI discovery failed: {error}"))
                })??,
            );
        }
        if files.is_empty() || files.len() > 1000 {
            return Err(MelcoraError::InvalidInput(
                "Select between 1 and 1000 video files".into(),
            ));
        }
        let mut seen = HashSet::new();
        let mut jobs = Vec::new();
        for path in files {
            let path = std::path::absolute(path)?;
            if crate::classify_category(&path) != crate::FileCategory::Video {
                return Err(MelcoraError::InvalidInput(format!(
                    "Unsupported video file: {}",
                    path.display()
                )));
            }
            let key = if cfg!(windows) {
                path.to_string_lossy().to_lowercase()
            } else {
                path.to_string_lossy().into_owned()
            };
            if !seen.insert(key) {
                continue;
            }
            let directory = if options.save_alongside_original {
                path.parent()
                    .ok_or_else(|| {
                        MelcoraError::InvalidInput("Source has no parent directory".into())
                    })?
                    .to_path_buf()
            } else {
                std::path::absolute(&options.output_directory)?
            };
            let job_container = options::resolve_output_container(&options.container, &path);
            let settings = BTreeMap::from([
                ("overwriteExisting".into(), options.overwrite.to_string()),
                ("outputSuffix".into(), options.suffix.clone()),
            ]);
            jobs.push(ConversionJob::create(
                path,
                directory,
                &job_container,
                Some(settings),
            ));
        }
        let total = jobs.len();
        let progress = Arc::new(BatchProgressTracker::new(total));
        let pause = current_pause_controller();
        let mut running = JoinSet::new();
        let mut results = Vec::with_capacity(total);
        let mut next = jobs.into_iter().enumerate();
        let mut exhausted = false;
        loop {
            while !exhausted && !token.is_cancelled() && running.len() < options.max_concurrent {
                let Some((index, job)) = next.next() else {
                    exhausted = true;
                    break;
                };
                let (locator, runner, statistics) = (
                    self.locator.clone(),
                    self.runner.clone(),
                    self.statistics.clone(),
                );
                let config = options.clone();
                let callback = on_progress.clone();
                let progress = progress.clone();
                let token = token.clone();
                let pause = pause.clone();
                running.spawn(async move {
                    let future = async {
                        if let Some(ctrl) = &pause {
                            ctrl.wait_if_paused(&token).await?;
                        }
                        let path = job.input_file_path.clone();
                        let id = job.id;
                        let name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        progress.report(
                            index,
                            ConversionProgress::new(id, &name, 0.0, 0, total),
                            &path,
                            false,
                            &callback,
                        );
                        let p = progress.clone();
                        let cb = callback.clone();
                        let input = path.clone();
                        let inner: ProgressCallback<ConversionProgress> =
                            Arc::new(move |event| p.report(index, event, &input, false, &cb));
                        let suffix = config.suffix.clone();
                        let extension = options::resolve_output_container(&config.container, &path);
                        let overwrite = config.overwrite;
                        let detected_crop = if config.crop_black_bars {
                            crop::detect_black_bars(
                                locator.as_ref(),
                                runner.as_ref(),
                                &path,
                                &token,
                            )
                            .await
                        } else {
                            None
                        };
                        if token.is_cancelled() {
                            return Err(MelcoraError::Cancelled);
                        }
                        let outcome = run_ffmpeg_job(
                            locator.as_ref(),
                            runner.as_ref(),
                            job,
                            inner,
                            token.clone(),
                            move |job| {
                                build_output_path_with_suffix(
                                    &job.output_directory,
                                    &job.input_file_path,
                                    &extension,
                                    &suffix,
                                    overwrite,
                                )
                            },
                            move |job, output| {
                                build_arguments_with_crop(
                                    &config,
                                    &job.input_file_path,
                                    output,
                                    detected_crop,
                                )
                            },
                        )
                        .await;
                        let result = match outcome {
                            Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
                            Err(error) => {
                                tracing::error!(%error,"Transcoding job failed");
                                ConversionResult::failure(id, error.to_string(), Duration::ZERO)
                            }
                            Ok(result) => result,
                        }
                        .with_input_path(&path);
                        progress.report(
                            index,
                            ConversionProgress::new(id, name, 100.0, 0, total),
                            &path,
                            true,
                            &callback,
                        );
                        if let Some(stats) = statistics {
                            let success = i32::from(result.is_success);
                            let bytes = if result.is_success {
                                match tokio::fs::metadata(&path).await {
                                    Ok(metadata) => metadata.len(),
                                    Err(error) => { tracing::warn!(%error, path=%path.display(), "Failed to read transcoded source size for statistics"); 0 }
                                }
                            } else {
                                0
                            };
                            match tokio::task::spawn_blocking(move || {
                                stats.record_operation_batch(
                                    StatsOperationKind::Transcoding,
                                    success,
                                    1 - success,
                                    bytes,
                                    &[("Video", success)],
                                )
                            }).await {
                                Ok(Ok(())) => {},
                                Ok(Err(error)) => tracing::warn!(%error, "Failed to save transcoding statistics"),
                                Err(error) => tracing::warn!(%error, "Transcoding statistics worker failed"),
                            }
                        }
                        Ok((index, result))
                    };
                    if let Some(controller) = pause.clone() {
                        with_pause_controller(controller, future).await
                    } else {
                        future.await
                    }
                });
            }
            if running.is_empty() {
                break;
            }
            match running.join_next().await {
                Some(Ok(Ok(result))) => results.push(result),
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
                        "Transcoding worker failed: {error}"
                    )));
                }
                None => break,
            }
        }
        if token.is_cancelled() && results.is_empty() {
            return Err(MelcoraError::Cancelled);
        }
        results.sort_by_key(|(index, _)| *index);
        Ok(results.into_iter().map(|(_, result)| result).collect())
    }
}
