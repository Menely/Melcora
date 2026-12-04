//! Исполнитель пакетной конвертации с маршрутизацией по категориям,
//! контролем параллелизма, агрегацией прогресса и обновлением статистики.

use super::plan::ConversionPlan;
use crate::process::{current_pause_controller, with_pause_controller};
use crate::statistics::{StatisticsStore, StatsOperationKind};
use crate::{
    ConversionJob, ConversionProgress, ConversionResult, EncoderCategory, MediaEncoder,
    MelcoraError, ProgressCallback, Result, TaskbarProgress, TaskbarProgressState,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, Span, error, info, warn};
use uuid::Uuid;

/// Оркестратор параллельной маршрутизации и выполнения плана конвертации.
pub struct ConversionOrchestrator {
    encoders: Vec<Arc<dyn MediaEncoder>>,
    taskbar: Arc<dyn TaskbarProgress>,
    stats: Option<Arc<StatisticsStore>>,
}

impl std::fmt::Debug for ConversionOrchestrator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConversionOrchestrator")
            .field("encoders_count", &self.encoders.len())
            .finish_non_exhaustive()
    }
}

impl ConversionOrchestrator {
    /// Создаёт оркестратор с набором зарегистрированных кодировщиков и сервисом панели задач.
    #[must_use]
    pub fn new(
        encoders: Vec<Arc<dyn MediaEncoder>>,
        taskbar: Arc<dyn TaskbarProgress>,
        stats: Option<Arc<StatisticsStore>>,
    ) -> Self {
        Self {
            encoders,
            taskbar,
            stats,
        }
    }

    /// Выполняет весь план конвертации по категориям с контролем параллелизма и прогресса.
    pub async fn execute_plan(
        &self,
        plan: &ConversionPlan,
        on_progress: ProgressCallback<ConversionProgress>,
        token: CancellationToken,
    ) -> Result<Vec<ConversionResult>> {
        let total_jobs = plan.total_jobs();
        if total_jobs == 0 {
            return Ok(Vec::new());
        }

        info!("Запуск пакетной конвертации: всего заданий {total_jobs}");
        self.taskbar
            .set_progress_state(TaskbarProgressState::Normal);
        self.taskbar.set_progress_percent(0.0);

        let completed_counter = Arc::new(AtomicUsize::new(0));
        let progress_map: Arc<Mutex<JobProgress>> = Arc::new(Mutex::new(JobProgress {
            jobs: HashMap::with_capacity(total_jobs),
            sum: 0.0,
        }));
        let mut all_results = Vec::with_capacity(total_jobs);

        let batches = [
            (
                EncoderCategory::Video,
                plan.video_jobs.as_slice(),
                plan.max_concurrent_video,
            ),
            (
                EncoderCategory::Audio,
                plan.audio_jobs.as_slice(),
                plan.max_concurrent_audio,
            ),
            (
                EncoderCategory::Image,
                plan.image_jobs.as_slice(),
                plan.max_concurrent_image,
            ),
            (
                EncoderCategory::Document,
                plan.document_jobs.as_slice(),
                plan.max_concurrent_document,
            ),
        ];

        for (category, jobs, max_concurrent) in batches {
            if jobs.is_empty() {
                continue;
            }
            if token.is_cancelled() {
                self.taskbar.reset();
                return Err(MelcoraError::Cancelled);
            }

            let batch_result = self
                .run_category_batch(
                    category,
                    jobs,
                    max_concurrent,
                    total_jobs,
                    &completed_counter,
                    &progress_map,
                    &on_progress,
                    &token,
                )
                .await;

            match batch_result {
                Ok(mut results) => all_results.append(&mut results),
                Err(MelcoraError::Cancelled) => {
                    self.taskbar.reset();
                    return Err(MelcoraError::Cancelled);
                }
                Err(err) => {
                    error!("Критическая ошибка пакетной конвертации: {err}");
                    self.taskbar.set_progress_state(TaskbarProgressState::Error);
                    return Err(err);
                }
            }
        }

        self.taskbar.reset();

        if let Some(stats) = &self.stats {
            record_conversion_stats(stats, plan, &all_results);
        }

        info!(
            "Пакетная конвертация завершена: успешно {}, с ошибкой {}",
            all_results.iter().filter(|res| res.is_success).count(),
            all_results.iter().filter(|res| !res.is_success).count(),
        );
        Ok(all_results)
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_category_batch(
        &self,
        category: EncoderCategory,
        jobs: &[ConversionJob],
        configured_parallelism: usize,
        total_jobs: usize,
        completed_counter: &Arc<AtomicUsize>,
        progress_map: &Arc<Mutex<JobProgress>>,
        on_progress: &ProgressCallback<ConversionProgress>,
        token: &CancellationToken,
    ) -> Result<Vec<ConversionResult>> {
        let parallelism = resolve_parallelism(category, configured_parallelism);
        let semaphore = Arc::new(Semaphore::new(parallelism));
        let pause_ctrl = current_pause_controller();
        let mut join_set = JoinSet::new();

        for job in jobs {
            if let Some(ctrl) = &pause_ctrl
                && let Err(err) = ctrl.wait_if_paused(token).await
            {
                join_set.abort_all();
                return Err(err);
            }
            if token.is_cancelled() {
                join_set.abort_all();
                return Err(MelcoraError::Cancelled);
            }

            let Some(encoder) = self.find_encoder(category, &job.target_format) else {
                let completed = completed_counter.fetch_add(1, Ordering::Relaxed) + 1;
                let overall = record_job_progress(progress_map, job.id, 100.0, total_jobs);
                let file_name = job_file_name(job);
                on_progress(
                    ConversionProgress::new(job.id, file_name, 100.0, completed, total_jobs)
                        .with_context(&job.input_file_path, overall),
                );
                join_set.spawn(std::future::ready(Ok(ConversionResult::failure(
                    job.id,
                    format!(
                        "Не найден кодировщик категории {category:?} для формата {}",
                        job.target_format
                    ),
                    Duration::ZERO,
                )
                .with_input_path(&job.input_file_path))));
                continue;
            };

            let permit = semaphore
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| MelcoraError::Cancelled)?;

            let job_clone = job.clone();
            let job_token = token.clone();
            let completed_ref = Arc::clone(completed_counter);
            let progress_map_ref = Arc::clone(progress_map);
            let progress_cb = Arc::clone(on_progress);
            let taskbar_ref = Arc::clone(&self.taskbar);

            let current_span = Span::current();
            let job_pause = pause_ctrl.clone();
            join_set.spawn(
                async move {
                    let _permit = permit;
                    let fut = execute_single_job(
                        encoder,
                        job_clone,
                        total_jobs,
                        completed_ref,
                        progress_map_ref,
                        progress_cb,
                        taskbar_ref,
                        job_token,
                    );
                    if let Some(ctrl) = job_pause {
                        with_pause_controller(ctrl, fut).await
                    } else {
                        fut.await
                    }
                }
                .instrument(current_span),
            );
        }

        collect_join_set_results(join_set, token).await
    }

    fn find_encoder(
        &self,
        category: EncoderCategory,
        target_format: &str,
    ) -> Option<Arc<dyn MediaEncoder>> {
        self.encoders
            .iter()
            .find(|enc| enc.category() == category && enc.supports(target_format))
            .cloned()
    }
}

#[allow(clippy::too_many_arguments)]
async fn execute_single_job(
    encoder: Arc<dyn MediaEncoder>,
    job: ConversionJob,
    total_jobs: usize,
    completed_counter: Arc<AtomicUsize>,
    progress_map: Arc<Mutex<JobProgress>>,
    on_progress: ProgressCallback<ConversionProgress>,
    taskbar: Arc<dyn TaskbarProgress>,
    token: CancellationToken,
) -> Result<ConversionResult> {
    let job_id = job.id;
    let input_path = job.input_file_path.clone();
    let file_name = job_file_name(&job);
    let target_fmt = job.target_format.clone();
    info!("Обработка «{file_name}» → {target_fmt}");

    let initial_overall = record_job_progress(&progress_map, job_id, 0.0, total_jobs);
    on_progress(
        ConversionProgress::new(
            job_id,
            file_name.clone(),
            0.0,
            completed_counter.load(Ordering::Relaxed),
            total_jobs,
        )
        .with_context(&input_path, initial_overall),
    );

    let completed_for_cb = Arc::clone(&completed_counter);
    let progress_map_for_cb = Arc::clone(&progress_map);
    let progress_for_cb = Arc::clone(&on_progress);
    let taskbar_for_cb = Arc::clone(&taskbar);
    let name_for_cb = file_name.clone();
    let input_for_cb = input_path.clone();

    let inner_progress: ProgressCallback<ConversionProgress> =
        Arc::new(move |report: ConversionProgress| {
            let done = completed_for_cb.load(Ordering::Relaxed);
            let overall = record_job_progress(
                &progress_map_for_cb,
                job_id,
                report.percent_complete,
                total_jobs,
            );
            taskbar_for_cb.set_progress_percent(overall);

            progress_for_cb(
                ConversionProgress::new(
                    job_id,
                    name_for_cb.clone(),
                    report.percent_complete,
                    done,
                    total_jobs,
                )
                .with_context(&input_for_cb, overall),
            );
        });

    let result = encoder
        .encode(job, inner_progress, token)
        .await?
        .with_input_path(&input_path);
    if result.is_success {
        info!(
            "Готово: «{file_name}» ({:.1} с)",
            result.duration.as_secs_f64()
        );
    } else {
        let msg = result
            .error_message
            .as_deref()
            .unwrap_or("неизвестная ошибка");
        error!("Ошибка «{file_name}»: {msg}");
    }
    let done_after = completed_counter.fetch_add(1, Ordering::Relaxed) + 1;
    let overall = record_job_progress(&progress_map, job_id, 100.0, total_jobs);
    taskbar.set_progress_percent(overall);
    on_progress(
        ConversionProgress::new(job_id, file_name, 100.0, done_after, total_jobs)
            .with_context(input_path, overall),
    );

    Ok(result)
}

async fn collect_join_set_results(
    mut join_set: JoinSet<Result<ConversionResult>>,
    token: &CancellationToken,
) -> Result<Vec<ConversionResult>> {
    let mut results = Vec::new();
    while let Some(joined) = join_set.join_next().await {
        match joined {
            Ok(Ok(result)) => results.push(result),
            Ok(Err(MelcoraError::Cancelled)) => {
                join_set.abort_all();
                return Err(MelcoraError::Cancelled);
            }
            Ok(Err(err)) => {
                join_set.abort_all();
                return Err(err);
            }
            Err(join_err) => {
                if token.is_cancelled() {
                    return Err(MelcoraError::Cancelled);
                }
                return Err(MelcoraError::ProcessFailed {
                    executable: "ConversionOrchestrator".to_string(),
                    exit_code: Some(-1),
                    message: format!("Аварийное завершение задачи конвертации: {join_err}"),
                });
            }
        }
    }
    Ok(results)
}

fn resolve_parallelism(category: EncoderCategory, configured: usize) -> usize {
    if configured > 0 {
        return configured.clamp(1, 16);
    }
    match category {
        EncoderCategory::Video => 2,
        EncoderCategory::Document => 1,
        EncoderCategory::Audio | EncoderCategory::Image => std::thread::available_parallelism()
            .map(|cpus| (cpus.get() / 2).clamp(2, 4))
            .unwrap_or(2),
    }
}

#[derive(Default)]
struct JobProgress {
    jobs: HashMap<Uuid, f64>,
    sum: f64,
}

fn record_job_progress(
    progress_map: &Mutex<JobProgress>,
    job_id: Uuid,
    percent: f64,
    total_jobs: usize,
) -> f64 {
    if total_jobs == 0 {
        return 100.0;
    }

    let clamped = if percent.is_finite() {
        percent.clamp(0.0, 100.0)
    } else {
        0.0
    };

    let Ok(mut guard) = progress_map.lock() else {
        return clamped / (total_jobs as f64);
    };
    let previous = guard.jobs.get(&job_id).copied().unwrap_or(0.0);
    if clamped > previous {
        guard.jobs.insert(job_id, clamped);
        guard.sum += clamped - previous;
    }
    (guard.sum / (total_jobs as f64)).clamp(0.0, 100.0)
}

fn job_file_name(job: &ConversionJob) -> String {
    job.input_file_path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| job.input_file_path.to_string_lossy().into_owned())
}

fn record_conversion_stats(
    stats: &StatisticsStore,
    plan: &ConversionPlan,
    results: &[ConversionResult],
) {
    let mut job_categories = HashMap::with_capacity(plan.total_jobs());
    for job in &plan.video_jobs {
        job_categories.insert(job.id, "Video");
    }
    for job in &plan.audio_jobs {
        job_categories.insert(job.id, "Audio");
    }
    for job in &plan.image_jobs {
        job_categories.insert(job.id, "Images");
    }
    for job in &plan.document_jobs {
        job_categories.insert(job.id, "Documents");
    }

    let mut success_count = 0i32;
    let mut failed_count = 0i32;
    let mut total_bytes = 0u64;
    let mut by_category: HashMap<&'static str, i32> = HashMap::new();

    for res in results {
        if res.is_success {
            success_count = success_count.saturating_add(1);
            let cat = job_categories.get(&res.job_id).copied().unwrap_or("Other");
            let entry = by_category.entry(cat).or_insert(0);
            *entry = entry.saturating_add(1);
            if let Some(path) = &res.output_file_path
                && let Ok(meta) = std::fs::metadata(path)
            {
                total_bytes = total_bytes.saturating_add(meta.len());
            }
        } else {
            failed_count = failed_count.saturating_add(1);
        }
    }

    let pairs: Vec<(&str, i32)> = by_category.into_iter().collect();
    if let Err(err) = stats.record_operation_batch(
        StatsOperationKind::Conversion,
        success_count,
        failed_count,
        total_bytes,
        &pairs,
    ) {
        warn!("Не удалось обновить подробную статистику конвертации: {err}");
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;
    #[test]
    fn progress_aggregation_is_monotonic_and_ignores_nonfinite_values() {
        let progress = Mutex::new(JobProgress::default());
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        assert_eq!(record_job_progress(&progress, first, 50.0, 2), 25.0);
        assert_eq!(record_job_progress(&progress, first, 10.0, 2), 25.0);
        assert_eq!(record_job_progress(&progress, second, f64::NAN, 2), 25.0);
        assert_eq!(record_job_progress(&progress, second, 100.0, 2), 75.0);
        assert_eq!(record_job_progress(&progress, first, 100.0, 2), 100.0);
    }
}
