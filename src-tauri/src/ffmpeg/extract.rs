//! Массовое извлечение потоков из медиаконтейнеров через `ffmpeg` и `ffprobe`.

use crate::ffmpeg::parser::{
    StreamDescriptor, from_media_stream_infos, parse_streams_csv, parse_streams_json,
    resolve_extension,
};
use crate::portable::output_path::{ensure_directory, ensure_rooted, truncate_text};
use crate::{
    ExtractionJob, ExtractionProgress, ExtractionResult, MediaStreamInfo, MelcoraError,
    ProcessRequest, ProcessRunner, ProgressCallback, Result, StreamExtractor, ToolLocator,
};
use async_trait::async_trait;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, Span, error, info, warn};

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
const EXTRACTION_TIMEOUT: Duration = Duration::from_secs(2 * 3600);
const MAX_ERROR_TEXT_CHARS: usize = 2000;
const MAX_PARALLEL_JOBS: usize = 2;

/// Реализация [`StreamExtractor`] поверх `ffmpeg` и `ffprobe`.
pub struct FfmpegStreamExtractor {
    tool_locator: Arc<dyn ToolLocator>,
    process_runner: Arc<dyn ProcessRunner>,
}

impl std::fmt::Debug for FfmpegStreamExtractor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FfmpegStreamExtractor")
            .finish_non_exhaustive()
    }
}

impl FfmpegStreamExtractor {
    /// Создаёт новый сервис извлечения потоков.
    #[must_use]
    pub fn new(tool_locator: Arc<dyn ToolLocator>, process_runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            tool_locator,
            process_runner,
        }
    }

    async fn process_single_job(
        &self,
        job: ExtractionJob,
        ffmpeg_path: &Path,
        on_progress: Option<ProgressCallback<ExtractionProgress>>,
        completed_counter: &AtomicUsize,
        cancellation_token: CancellationToken,
    ) -> Result<ExtractionResult> {
        if cancellation_token.is_cancelled() {
            return Err(MelcoraError::Cancelled);
        }

        if !job.input_file_path.is_file() {
            return Ok(ExtractionResult::failure(
                job.id,
                format!("Файл не найден: {}", job.input_file_path.display()),
            ));
        }

        let base_name = job
            .input_file_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("output")
            .to_owned();

        let output_dir = match prepare_output_directory(&job, &base_name) {
            Ok(dir) => dir,
            Err(err) => return Ok(ExtractionResult::failure(job.id, err.to_string())),
        };

        let streams = self.resolve_streams(&job, &cancellation_token).await?;
        let targets = select_streams(&job, &streams);

        if targets.is_empty() {
            return Ok(ExtractionResult::failure(
                job.id,
                "Не найдено ни одного потока, соответствующего выбранным параметрам извлечения.",
            ));
        }

        let (args, expected_outputs) =
            build_ffmpeg_arguments(&job, &base_name, &output_dir, &targets);
        info!(
            "Извлечение дорожек из «{base_name}» (выбрано: {})",
            targets.len()
        );

        let mut req = ProcessRequest::new(ffmpeg_path, args);
        req.timeout = Some(EXTRACTION_TIMEOUT);

        let completed_now = completed_counter.load(Ordering::Acquire);
        let job_id = job.id;
        let cb_name = base_name.clone();
        let output_cb = on_progress.as_ref().map(|progress| {
            let cb = Arc::clone(progress);
            Arc::new(move |_line: &str| {
                cb(ExtractionProgress {
                    job_id,
                    file_name: cb_name.clone(),
                    percent_complete: 50.0,
                    completed_jobs: completed_now,
                });
            }) as Arc<dyn Fn(&str) + Send + Sync>
        });

        let proc_result = match self
            .process_runner
            .run(req, cancellation_token, output_cb)
            .await
        {
            Ok(out) => out,
            Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
            Err(MelcoraError::Timeout { timeout_secs, .. }) => {
                error!(file = %base_name, timeout_secs, "Превышено время извлечения потоков");
                return Ok(ExtractionResult::failure(
                    job.id,
                    format!("Превышено время ожидания извлечения ({timeout_secs} с)."),
                ));
            }
            Err(err) => {
                error!(error = %err, file = %base_name, "Ошибка при извлечении потоков");
                return Ok(ExtractionResult::failure(job.id, err.to_string()));
            }
        };

        Ok(validate_extraction_result(
            job.id,
            &base_name,
            &proc_result,
            &expected_outputs,
        ))
    }

    async fn resolve_streams(
        &self,
        job: &ExtractionJob,
        cancellation_token: &CancellationToken,
    ) -> Result<Vec<StreamDescriptor>> {
        if let Some(ref known) = job.known_streams
            && !known.is_empty()
        {
            return Ok(from_media_stream_infos(known));
        }

        let ffprobe_path = self.tool_locator.ffprobe_path()?;
        let mut req = ProcessRequest::new(
            ffprobe_path,
            vec![
                "-v".to_owned(),
                "error".to_owned(),
                "-show_entries".to_owned(),
                "stream=index,codec_name,codec_type".to_owned(),
                "-of".to_owned(),
                "csv=p=0".to_owned(),
                ensure_rooted(&job.input_file_path),
            ],
        );
        req.timeout = Some(PROBE_TIMEOUT);

        match self
            .process_runner
            .run(req, cancellation_token.clone(), None)
            .await
        {
            Ok(res) if res.is_success() => Ok(parse_streams_csv(&res.standard_output)),
            Ok(res) => {
                warn!(
                    file = %job.input_file_path.display(),
                    stderr = %res.standard_error,
                    "ffprobe не смог прочитать потоки"
                );
                Ok(Vec::new())
            }
            Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
            Err(MelcoraError::Timeout { .. }) => {
                warn!(
                    file = %job.input_file_path.display(),
                    "Истекло время ожидания ffprobe при чтении потоков"
                );
                Ok(Vec::new())
            }
            Err(err) => {
                warn!(error = %err, file = %job.input_file_path.display(), "Сбой ffprobe");
                Ok(Vec::new())
            }
        }
    }
}

#[async_trait]
impl StreamExtractor for FfmpegStreamExtractor {
    async fn extract(
        &self,
        jobs: Vec<ExtractionJob>,
        on_progress: Option<ProgressCallback<ExtractionProgress>>,
        cancellation_token: CancellationToken,
    ) -> Result<Vec<ExtractionResult>> {
        info!(count = jobs.len(), "Начало массового извлечения потоков");
        if jobs.is_empty() {
            return Ok(Vec::new());
        }

        let ffmpeg_path = match self.tool_locator.ffmpeg_path() {
            Ok(path) => path,
            Err(err) => {
                error!(error = %err, "FFmpeg не найден; прерывание извлечения");
                return Ok(jobs
                    .into_iter()
                    .map(|job| {
                        ExtractionResult::failure(
                            job.id,
                            "FFmpeg не найден. Проверьте наличие папки tools/ffmpeg рядом с программой.",
                        )
                    })
                    .collect());
            }
        };

        let total = jobs.len();
        let completed_counter = Arc::new(AtomicUsize::new(0));

        if total == 1 {
            let Some(job) = jobs.into_iter().next() else {
                return Ok(Vec::new());
            };
            let job_id = job.id;
            let file_name = job
                .input_file_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("file")
                .to_owned();
            let res = self
                .process_single_job(
                    job,
                    &ffmpeg_path,
                    on_progress.clone(),
                    &completed_counter,
                    cancellation_token,
                )
                .await?;
            if let Some(cb) = on_progress {
                cb(ExtractionProgress {
                    job_id,
                    file_name,
                    percent_complete: 100.0,
                    completed_jobs: 1,
                });
            }
            return Ok(vec![res]);
        }

        let semaphore = Arc::new(Semaphore::new(MAX_PARALLEL_JOBS));
        let mut join_set = JoinSet::new();
        let mut results: Vec<Option<ExtractionResult>> = vec![None; total];

        for (idx, job) in jobs.into_iter().enumerate() {
            let permit = semaphore
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| MelcoraError::Cancelled)?;

            let tool_locator = Arc::clone(&self.tool_locator);
            let process_runner = Arc::clone(&self.process_runner);
            let ffmpeg = ffmpeg_path.clone();
            let progress_cb = on_progress.clone();
            let counter = Arc::clone(&completed_counter);
            let token = cancellation_token.clone();

            let current_span = Span::current();
            join_set.spawn(
                async move {
                    let _permit = permit;
                    let extractor = FfmpegStreamExtractor::new(tool_locator, process_runner);
                    let job_id = job.id;
                    let file_name = job
                        .input_file_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("file")
                        .to_owned();

                    let result = extractor
                        .process_single_job(job, &ffmpeg, progress_cb.clone(), &counter, token)
                        .await?;
                    let done = counter.fetch_add(1, Ordering::AcqRel) + 1;

                    if let Some(cb) = progress_cb {
                        cb(ExtractionProgress {
                            job_id,
                            file_name,
                            percent_complete: 100.0,
                            completed_jobs: done,
                        });
                    }

                    Ok::<(usize, ExtractionResult), MelcoraError>((idx, result))
                }
                .instrument(current_span),
            );
        }

        while let Some(joined) = join_set.join_next().await {
            match joined {
                Ok(Ok((idx, res))) => {
                    if let Some(slot) = results.get_mut(idx) {
                        *slot = Some(res);
                    }
                }
                Ok(Err(MelcoraError::Cancelled)) => {
                    join_set.abort_all();
                    return Err(MelcoraError::Cancelled);
                }
                Ok(Err(err)) => return Err(err),
                Err(_) => return Err(MelcoraError::Cancelled),
            }
        }

        Ok(results.into_iter().flatten().collect())
    }

    async fn inspect_streams(
        &self,
        file_path: &Path,
        cancellation_token: CancellationToken,
    ) -> Result<Vec<MediaStreamInfo>> {
        let ffprobe_path = match self.tool_locator.ffprobe_path() {
            Ok(path) => path,
            Err(_) => return Ok(Vec::new()),
        };

        let mut req = ProcessRequest::new(
            ffprobe_path,
            vec![
                "-v".to_owned(),
                "quiet".to_owned(),
                "-print_format".to_owned(),
                "json".to_owned(),
                "-show_streams".to_owned(),
                ensure_rooted(file_path),
            ],
        );
        req.timeout = Some(PROBE_TIMEOUT);

        match self.process_runner.run(req, cancellation_token, None).await {
            Ok(res) if res.is_success() && !res.standard_output.trim().is_empty() => {
                Ok(parse_streams_json(&res.standard_output))
            }
            Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
            Err(err) => {
                warn!(error = %err, file = %file_path.display(), "Ошибка получения списка потоков");
                Ok(Vec::new())
            }
            Ok(_) => Ok(Vec::new()),
        }
    }
}

fn prepare_output_directory(job: &ExtractionJob, base_name: &str) -> Result<PathBuf> {
    ensure_directory(&job.output_directory)?;
    if !job.flags.create_subfolder {
        return Ok(job.output_directory.clone());
    }

    let sub = job.output_directory.join(base_name);
    ensure_directory(&sub)?;
    Ok(sub)
}

fn select_streams<'a>(
    job: &ExtractionJob,
    streams: &'a [StreamDescriptor],
) -> Vec<&'a StreamDescriptor> {
    if let Some(ref selected) = job.selected_streams
        && selected.is_empty()
    {
        return Vec::new();
    }

    let selected_set: Option<HashSet<i32>> = job
        .selected_streams
        .as_ref()
        .map(|list| list.iter().copied().collect());

    let mut chosen: Vec<&StreamDescriptor> = streams
        .iter()
        .filter(|stream| is_requested_kind(job, stream.kind))
        .filter(|stream| {
            selected_set
                .as_ref()
                .is_none_or(|set| set.contains(&stream.index))
        })
        .collect();

    chosen.sort_by_key(|stream| stream.index);
    chosen
}

const fn is_requested_kind(job: &ExtractionJob, kind: &str) -> bool {
    match kind.as_bytes() {
        b"v" => job.flags.extract_video,
        b"a" => job.flags.extract_audio,
        b"s" => job.flags.extract_subtitles,
        b"t" => job.flags.extract_fonts,
        _ => false,
    }
}

fn build_ffmpeg_arguments(
    job: &ExtractionJob,
    base_name: &str,
    output_dir: &Path,
    targets: &[&StreamDescriptor],
) -> (Vec<String>, Vec<PathBuf>) {
    let mut args = vec![
        "-nostdin".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
        "-i".to_owned(),
        ensure_rooted(&job.input_file_path),
    ];

    let mut expected_outputs = Vec::with_capacity(targets.len());
    let multi = targets.len() > 1;

    for stream in targets {
        let ext = resolve_extension(stream, job.flags.pack_to_containers);
        let file_name = if multi {
            format!("{base_name}_{}_{}.{ext}", stream.kind, stream.index)
        } else {
            format!("{base_name}_{}.{ext}", stream.kind)
        };
        let output_path = output_dir.join(file_name);

        args.push("-map".to_owned());
        args.push(format!("0:{}", stream.index));
        args.push(format!("-c:{}:0", stream.kind));
        args.push("copy".to_owned());
        args.push(ensure_rooted(&output_path));

        expected_outputs.push(output_path);
    }

    (args, expected_outputs)
}

fn validate_extraction_result(
    job_id: uuid::Uuid,
    base_name: &str,
    process_result: &crate::ProcessOutput,
    expected_outputs: &[PathBuf],
) -> ExtractionResult {
    if !process_result.is_success() {
        let err_text = truncate_text(&process_result.standard_error, MAX_ERROR_TEXT_CHARS);
        error!(file = %base_name, error = %err_text, "Ошибка извлечения потоков");
        return ExtractionResult::failure(job_id, err_text);
    }

    let missing: Vec<String> = expected_outputs
        .iter()
        .filter(|path| !path.is_file())
        .filter_map(|path| path.file_name().and_then(|n| n.to_str()).map(str::to_owned))
        .collect();

    if !missing.is_empty() {
        return ExtractionResult::failure(
            job_id,
            format!(
                "FFmpeg завершился без ошибки, но следующие файлы не созданы: {}",
                missing.join(", ")
            ),
        );
    }

    info!(
        "Готово: из «{base_name}» извлечено файлов: {}",
        expected_outputs.len()
    );
    ExtractionResult::success(job_id)
}
