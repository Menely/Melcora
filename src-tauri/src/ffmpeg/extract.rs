//! Batch stream extraction from media containers via `ffmpeg` and `ffprobe`.

use crate::ffmpeg::parser::{
    StreamDescriptor, from_media_stream_infos, parse_progress, parse_streams_csv,
    parse_streams_json, resolve_extension,
};
use crate::ffmpeg::runner_base::probe_duration;
use crate::portable::output_path::{ensure_directory, ensure_rooted, truncate_text};
use crate::process::{current_pause_controller, with_pause_controller};
use crate::{
    ExtractionJob, ExtractionProgress, ExtractionResult, MediaStreamInfo, MelcoraError,
    ProcessRequest, ProcessRunner, ProgressCallback, Result, StreamExtractor, ToolLocator,
};
use async_trait::async_trait;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, Span, error, info, warn};

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
const EXTRACTION_TIMEOUT: Duration = Duration::from_secs(2 * 3600);
const MAX_ERROR_TEXT_CHARS: usize = 2000;
const MAX_PARALLEL_JOBS: usize = 2;

/// [`StreamExtractor`] implementation backed by `ffmpeg` and `ffprobe`.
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
    /// Creates a new stream extraction service.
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
        completed_counter: &Arc<AtomicUsize>,
        cancellation_token: CancellationToken,
    ) -> Result<ExtractionResult> {
        if cancellation_token.is_cancelled() {
            return Err(MelcoraError::Cancelled);
        }
        if let Some(ctrl) = current_pause_controller() {
            ctrl.wait_if_paused(&cancellation_token).await?;
        }

        let input_path = job.input_file_path.clone();

        if !job.input_file_path.is_file() {
            return Ok(ExtractionResult::failure(
                job.id,
                format!("File not found: {}", job.input_file_path.display()),
            )
            .with_input_path(&input_path));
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
            Err(err) => {
                return Ok(
                    ExtractionResult::failure(job.id, err.to_string()).with_input_path(&input_path)
                );
            }
        };

        let streams = self.resolve_streams(&job, &cancellation_token).await?;
        let targets = select_streams(&job, &streams);

        if targets.is_empty() {
            return Ok(ExtractionResult::failure(
                job.id,
                "No streams matched the selected extraction options.",
            )
            .with_input_path(&input_path));
        }

        let has_timed_streams = targets.iter().any(|stream| stream.kind != "t");
        let source_duration = if has_timed_streams {
            probe_duration(
                self.tool_locator.as_ref(),
                self.process_runner.as_ref(),
                &job.input_file_path,
                &cancellation_token,
            )
            .await?
        } else {
            Duration::ZERO
        };

        let (mut args, expected_outputs) =
            build_ffmpeg_arguments(&job, &base_name, &output_dir, &targets);
        let mut staging = reserve_extraction_outputs(&expected_outputs, &mut args)?;
        info!(
            "Extracting tracks from \"{base_name}\" (selected: {})",
            targets.len()
        );

        let mut req = ProcessRequest::new(ffmpeg_path, args);
        req.timeout = Some(EXTRACTION_TIMEOUT);
        let output_cb = build_extraction_output_cb(
            job.id,
            &base_name,
            source_duration,
            on_progress.as_ref(),
            completed_counter,
        );

        let proc_result = match self
            .process_runner
            .run(req, cancellation_token, output_cb)
            .await
        {
            Ok(out) => out,
            Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
            Err(MelcoraError::Timeout { timeout_secs, .. }) => {
                error!(file = %base_name, timeout_secs, "Stream extraction timed out");
                return Ok(ExtractionResult::failure(
                    job.id,
                    format!("Extraction timed out after {timeout_secs} s."),
                )
                .with_input_path(&input_path));
            }
            Err(err) => {
                error!(error = %err, file = %base_name, "Error extracting streams");
                return Ok(
                    ExtractionResult::failure(job.id, err.to_string()).with_input_path(&input_path)
                );
            }
        };

        let result =
            validate_extraction_result(job.id, &base_name, &proc_result, &staging.temporaries)
                .with_input_path(&input_path);
        if !result.is_success {
            return Ok(result);
        }
        Ok(commit_extraction_outputs(
            job.id,
            &input_path,
            &mut staging,
            result,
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
            .run_structured(req, cancellation_token.clone())
            .await
        {
            Ok(res) if res.is_success() => Ok(parse_streams_csv(&res.standard_output)),
            Ok(res) => {
                warn!(
                    file = %job.input_file_path.display(),
                    stderr = %res.standard_error,
                    "ffprobe failed to read streams"
                );
                Ok(Vec::new())
            }
            Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
            Err(MelcoraError::Timeout { .. }) => {
                warn!(
                    file = %job.input_file_path.display(),
                    "ffprobe timed out while reading streams"
                );
                Ok(Vec::new())
            }
            Err(err) => {
                warn!(error = %err, file = %job.input_file_path.display(), "ffprobe failed");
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
        info!(count = jobs.len(), "Starting batch stream extraction");
        if jobs.is_empty() {
            return Ok(Vec::new());
        }

        let ffmpeg_path = match self.tool_locator.ffmpeg_path() {
            Ok(path) => path,
            Err(err) => {
                error!(error = %err, "FFmpeg not found; aborting extraction");
                return Ok(jobs
                    .into_iter()
                    .map(|job| {
                        ExtractionResult::failure(
                            job.id,
                            "FFmpeg not found. Check that the tools/ffmpeg directory exists next to the application.",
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
        let pause = current_pause_controller();
        let mut join_set = JoinSet::new();
        let mut results: Vec<Option<ExtractionResult>> = vec![None; total];

        for (idx, job) in jobs.into_iter().enumerate() {
            if let Some(ctrl) = &pause
                && let Err(err) = ctrl.wait_if_paused(&cancellation_token).await
            {
                join_set.abort_all();
                return Err(err);
            }
            if cancellation_token.is_cancelled() {
                join_set.abort_all();
                return Err(MelcoraError::Cancelled);
            }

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
            let task_pause = pause.clone();

            let current_span = Span::current();
            join_set.spawn(
                async move {
                    let _permit = permit;
                    let future = async {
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
                    };
                    if let Some(ctrl) = task_pause {
                        with_pause_controller(ctrl, future).await
                    } else {
                        future.await
                    }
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

        match self
            .process_runner
            .run_structured(req, cancellation_token)
            .await
        {
            Ok(res) if res.is_success() && !res.standard_output.trim().is_empty() => {
                Ok(parse_streams_json(&res.standard_output))
            }
            Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
            Err(err) => {
                warn!(error = %err, file = %file_path.display(), "Failed to retrieve stream list");
                Ok(Vec::new())
            }
            Ok(_) => Ok(Vec::new()),
        }
    }
}

struct ReservedExtractionOutputs {
    reservations: Vec<crate::portable::output_path::OutputReservation>,
    temporaries: Vec<PathBuf>,
    guards: Vec<crate::portable::output_path::TempFileGuard>,
}

fn reserve_extraction_outputs(
    expected_outputs: &[PathBuf],
    args: &mut [String],
) -> Result<ReservedExtractionOutputs> {
    let mut reservations = Vec::with_capacity(expected_outputs.len());
    let mut temporaries = Vec::with_capacity(expected_outputs.len());
    let mut guards = Vec::with_capacity(expected_outputs.len());

    for path in expected_outputs {
        let reservation =
            crate::portable::output_path::OutputReservation::acquire(path.clone(), false)?;
        let temporary = crate::portable::build_temp_output_path(reservation.path());
        let original_arg = ensure_rooted(path);
        for argument in args.iter_mut() {
            if *argument == original_arg {
                *argument = ensure_rooted(&temporary);
            }
        }
        guards.push(crate::portable::output_path::TempFileGuard::new(
            temporary.clone(),
        ));
        temporaries.push(temporary);
        reservations.push(reservation);
    }

    Ok(ReservedExtractionOutputs {
        reservations,
        temporaries,
        guards,
    })
}

type OutputLineCallback = Arc<dyn Fn(&str) + Send + Sync>;

fn build_extraction_output_cb(
    job_id: uuid::Uuid,
    base_name: &str,
    source_duration: Duration,
    on_progress: Option<&ProgressCallback<ExtractionProgress>>,
    completed_counter: &Arc<AtomicUsize>,
) -> Option<OutputLineCallback> {
    let progress = on_progress?;
    let cb = Arc::clone(progress);
    let cb_name = base_name.to_owned();
    let started = Instant::now();
    let throttle = Arc::new(Mutex::new((
        started
            .checked_sub(Duration::from_secs(1))
            .unwrap_or(started),
        -1.0_f64,
    )));
    let completed_ref = Arc::clone(completed_counter);

    Some(Arc::new(move |line: &str| {
        let Some(percent) = parse_progress(line, source_duration) else {
            return;
        };
        if let Ok(mut guard) = throttle.lock() {
            let (prev_time, prev_pct) = *guard;
            let enough_time = prev_time.elapsed() >= Duration::from_millis(50);
            let enough_delta = (percent - prev_pct).abs() >= 0.5;
            if percent < 99.9 && (!enough_time || !enough_delta) {
                return;
            }
            *guard = (Instant::now(), percent);
        }
        cb(ExtractionProgress {
            job_id,
            file_name: cb_name.clone(),
            percent_complete: percent,
            completed_jobs: completed_ref.load(Ordering::Acquire),
        });
    }))
}

fn commit_extraction_outputs(
    job_id: uuid::Uuid,
    input_path: &Path,
    staging: &mut ReservedExtractionOutputs,
    mut result: ExtractionResult,
) -> ExtractionResult {
    for ((reservation, temporary), guard) in staging
        .reservations
        .iter()
        .zip(&staging.temporaries)
        .zip(&mut staging.guards)
    {
        if let Err(err) = reservation.commit(temporary) {
            error!(
                error = %err,
                path = %reservation.path().display(),
                "Failed to save extracted stream"
            );
            return ExtractionResult::failure(job_id, format!("Failed to save output: {err}"))
                .with_input_path(input_path);
        }
        guard.disarm();
    }
    if let Some(first_output) = staging.reservations.first() {
        result = result.with_output_path(first_output.path());
    }
    result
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

fn sanitize_file_component(raw: &str) -> String {
    raw.chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn build_output_file_name(
    base_name: &str,
    stream: &StreamDescriptor,
    meta: Option<&MediaStreamInfo>,
    multi: bool,
    pack_to_containers: bool,
) -> String {
    if stream.kind == "t"
        && let Some(info) = meta
        && !info.filename.trim().is_empty()
        && let Some(raw_name) = Path::new(info.filename.trim())
            .file_name()
            .and_then(|n| n.to_str())
    {
        let clean = sanitize_file_component(raw_name);
        if !clean.is_empty() && clean != "." && clean != ".." {
            return clean;
        }
    }

    let ext = resolve_extension(stream, pack_to_containers);
    let lang_suffix = meta
        .map(|info| info.language.trim())
        .filter(|lang| !lang.is_empty() && !lang.eq_ignore_ascii_case("und"))
        .map(sanitize_file_component)
        .filter(|lang| !lang.is_empty())
        .map(|lang| format!("_{}", lang.to_ascii_lowercase()))
        .unwrap_or_default();

    if multi {
        format!(
            "{base_name}_{}_{}{lang_suffix}.{ext}",
            stream.kind, stream.index
        )
    } else {
        format!("{base_name}_{}{lang_suffix}.{ext}", stream.kind)
    }
}

fn build_ffmpeg_arguments(
    job: &ExtractionJob,
    base_name: &str,
    output_dir: &Path,
    targets: &[&StreamDescriptor],
) -> (Vec<String>, Vec<PathBuf>) {
    let has_timed = targets.iter().any(|stream| stream.kind != "t");
    let mut args = vec![
        "-nostdin".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
    ];
    if has_timed {
        args.extend([
            "-stats".to_owned(),
            "-stats_period".to_owned(),
            "0.25".to_owned(),
        ]);
    }
    args.extend(["-i".to_owned(), ensure_rooted(&job.input_file_path)]);

    let meta_by_index: HashMap<i32, &MediaStreamInfo> = job
        .known_streams
        .as_ref()
        .map(|list| list.iter().map(|info| (info.index, info)).collect())
        .unwrap_or_default();

    let mut expected_outputs = Vec::with_capacity(targets.len());
    let multi = targets.len() > 1;

    for stream in targets {
        let meta = meta_by_index.get(&stream.index).copied();
        let file_name =
            build_output_file_name(base_name, stream, meta, multi, job.flags.pack_to_containers);
        let output_path = output_dir.join(file_name);

        if stream.kind == "t" {
            let input_index = args
                .iter()
                .position(|arg| arg == "-i")
                .unwrap_or(args.len());
            args.splice(
                input_index..input_index,
                [
                    format!("-dump_attachment:{}", stream.index),
                    ensure_rooted(&output_path),
                ],
            );
            expected_outputs.push(output_path);
            continue;
        }
        args.push("-map".to_owned());
        args.push(format!("0:{}", stream.index));
        args.push(format!("-c:{}:0", stream.kind));
        args.push("copy".to_owned());
        args.push(ensure_rooted(&output_path));

        expected_outputs.push(output_path);
    }

    if !has_timed {
        args.extend([
            "-t".to_owned(),
            "0".to_owned(),
            "-f".to_owned(),
            "null".to_owned(),
            "-".to_owned(),
        ]);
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
        error!(file = %base_name, error = %err_text, "Stream extraction failed");
        return ExtractionResult::failure(job_id, err_text);
    }

    let missing: Vec<String> = expected_outputs
        .iter()
        .filter(|path| !crate::portable::output_path::is_nonempty_file(path))
        .filter_map(|path| path.file_name().and_then(|n| n.to_str()).map(str::to_owned))
        .collect();

    if !missing.is_empty() {
        return ExtractionResult::failure(
            job_id,
            format!(
                "FFmpeg exited without error, but the following files were not created: {}",
                missing.join(", ")
            ),
        );
    }

    info!(
        "Done: extracted {} file(s) from \"{base_name}\"",
        expected_outputs.len()
    );
    ExtractionResult::success(job_id)
}

#[cfg(test)]
mod regression_tests {
    use super::*;
    #[test]
    fn font_attachment_is_dumped_before_input_without_output_muxer() {
        let flags = crate::ExtractionFlags {
            extract_fonts: true,
            ..Default::default()
        };
        let job = ExtractionJob::create("input.mkv", "out", flags, None, None);
        let font = StreamDescriptor {
            index: 2,
            kind: "t",
            codec: "ttf".to_owned(),
        };
        let (args, outputs) = build_ffmpeg_arguments(&job, "input", Path::new("out"), &[&font]);
        let dump = args.iter().position(|a| a == "-dump_attachment:2");
        let input = args.iter().position(|a| a == "-i");
        assert!(dump.is_some_and(|position| input.is_some_and(|input| position < input)));
        assert!(!args.iter().any(|a| a == "-c:t:0"));
        assert!(!args.iter().any(|a| a == "-stats"));
        assert_eq!(outputs.len(), 1);
    }

    #[test]
    fn output_names_preserve_attachment_filename_and_audio_language() {
        let known = vec![
            MediaStreamInfo {
                index: 1,
                stream_type: "audio".to_owned(),
                codec: "aac".to_owned(),
                language: "rus".to_owned(),
                ..MediaStreamInfo::default()
            },
            MediaStreamInfo {
                index: 4,
                stream_type: "attachment".to_owned(),
                codec: "ttf".to_owned(),
                filename: "../fonts/DejaVuSans.ttf".to_owned(),
                ..MediaStreamInfo::default()
            },
        ];
        let job = ExtractionJob::create(
            "episode.mkv",
            "out",
            crate::ExtractionFlags::default(),
            None,
            Some(known),
        );
        let audio = StreamDescriptor {
            index: 1,
            kind: "a",
            codec: "aac".to_owned(),
        };
        let font = StreamDescriptor {
            index: 4,
            kind: "t",
            codec: "ttf".to_owned(),
        };
        let (args, outputs) =
            build_ffmpeg_arguments(&job, "episode", Path::new("out"), &[&audio, &font]);

        assert!(args.iter().any(|a| a == "-stats"));
        assert_eq!(outputs[0], PathBuf::from("out").join("episode_a_1_rus.m4a"));
        assert_eq!(outputs[1], PathBuf::from("out").join("DejaVuSans.ttf"));
    }

    #[tokio::test]
    async fn extraction_respects_pause_controller_and_reports_paths() -> Result<()> {
        use crate::{OutputCallback, ProcessOutput, StreamExtractor};
        use async_trait::async_trait;
        use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
        use tempfile::TempDir;

        struct StubLocator {
            tool: PathBuf,
        }
        impl ToolLocator for StubLocator {
            fn ffmpeg_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
            fn ffprobe_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
            fn qaac_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
            fn refalac_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
            fn mkvmerge_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
            fn image_magick_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
            fn libre_office_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
            fn ytdlp_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
            fn deno_path(&self) -> Result<PathBuf> {
                Ok(self.tool.clone())
            }
        }
        struct FakeRunner {
            started: AtomicBool,
        }
        #[async_trait]
        impl ProcessRunner for FakeRunner {
            async fn run(
                &self,
                request: ProcessRequest,
                _token: CancellationToken,
                _on_line: Option<OutputCallback>,
            ) -> Result<ProcessOutput> {
                self.started.store(true, AtomicOrdering::Release);
                if let Some(last) = request.arguments.last() {
                    let _ = std::fs::write(last, b"stream");
                }
                Ok(ProcessOutput {
                    exit_code: 0,
                    standard_output: String::new(),
                    standard_error: String::new(),
                    is_output_truncated: false,
                })
            }
        }

        let dir = TempDir::new()?;
        let src = dir.path().join("clip.mkv");
        let out_dir = dir.path().join("out");
        std::fs::write(&src, b"source")?;

        let pause = crate::process::PauseController::new();
        assert!(pause.pause());

        let locator = Arc::new(StubLocator { tool: src.clone() });
        let runner = Arc::new(FakeRunner {
            started: AtomicBool::new(false),
        });
        let extractor = FfmpegStreamExtractor::new(locator, runner.clone());
        let job = ExtractionJob::create(
            &src,
            &out_dir,
            crate::ExtractionFlags::default(),
            Some(vec![1]),
            Some(vec![MediaStreamInfo {
                index: 1,
                stream_type: "audio".to_owned(),
                codec: "aac".to_owned(),
                language: "rus".to_owned(),
                ..MediaStreamInfo::default()
            }]),
        );

        let token = CancellationToken::new();
        let pause_task = Arc::clone(&pause);
        let resumer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            pause_task.resume();
        });
        let results =
            with_pause_controller(pause, extractor.extract(vec![job], None, token)).await?;
        let _ = resumer.await;

        assert!(runner.started.load(AtomicOrdering::Acquire));
        assert_eq!(results.len(), 1);
        assert!(results[0].is_success);
        assert_eq!(
            results[0].input_file_path.as_deref(),
            Some(src.to_string_lossy().as_ref())
        );
        assert!(results[0].output_path.is_some());
        Ok(())
    }
}
