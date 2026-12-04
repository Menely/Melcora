//! Общий каркас выполнения заданий кодирования через `ffmpeg` с определением
//! длительности, отслеживанием прогресса, атомарной записью и очисткой временного файла.

use crate::ffmpeg::parser::{extract_meaningful_error, parse_progress};
use crate::portable::output_path::{
    TempFileGuard, build_temp_output_path, ensure_directory, ensure_not_same_as_input,
    ensure_rooted, truncate_text,
};
use crate::{
    ConversionJob, ConversionProgress, ConversionResult, MelcoraError, ProcessRequest,
    ProcessRunner, ProgressCallback, Result, ToolLocator,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, warn};

const ENCODING_TIMEOUT: Duration = Duration::from_secs(6 * 3600);
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ERROR_TEXT_CHARS: usize = 2000;

/// Выполняет полный цикл кодирования через `ffmpeg`, принимая функции построения
/// итогового пути и списка аргументов.
pub async fn run_ffmpeg_job<FPath, FArgs>(
    tool_locator: &dyn ToolLocator,
    process_runner: &dyn ProcessRunner,
    job: ConversionJob,
    on_progress: ProgressCallback<ConversionProgress>,
    cancellation_token: CancellationToken,
    build_output_path: FPath,
    build_arguments: FArgs,
) -> Result<ConversionResult>
where
    FPath: FnOnce(&ConversionJob) -> PathBuf,
    FArgs: FnOnce(&ConversionJob, &Path) -> Vec<String>,
{
    if !job.input_file_path.is_file() {
        return Ok(ConversionResult::failure(
            job.id,
            format!("Исходный файл не найден: {}", job.input_file_path.display()),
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

    let ffmpeg_path = match tool_locator.ffmpeg_path() {
        Ok(path) => path,
        Err(err) => {
            warn!(error = %err, job_id = %job.id, "FFmpeg не найден для задания");
            return Ok(ConversionResult::failure(
                job.id,
                "FFmpeg не найден. Проверьте наличие папки tools/ffmpeg рядом с программой.",
                Duration::ZERO,
            ));
        }
    };

    let output_path = ensure_not_same_as_input(&job.input_file_path, build_output_path(&job));
    let reservation = crate::portable::output_path::OutputReservation::acquire(
        output_path,
        crate::should_overwrite_existing(&job.encoder_settings),
    )?;
    let output_path = reservation.path().to_path_buf();
    let temp_path = build_temp_output_path(&output_path);
    let args = build_arguments(&job, &temp_path);

    let source_duration = probe_duration(
        tool_locator,
        process_runner,
        &job.input_file_path,
        &cancellation_token,
    )
    .await?;

    let file_name = job
        .input_file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_owned();

    let mut temp_guard = TempFileGuard::new(temp_path.clone());
    let started = Instant::now();

    let mut req = ProcessRequest::new(ffmpeg_path, args);
    req.timeout = Some(ENCODING_TIMEOUT);

    let job_id = job.id;
    let cb_file = file_name.clone();
    let cb_progress = Arc::clone(&on_progress);
    let last_emit = Arc::new(Mutex::new((
        started
            .checked_sub(Duration::from_secs(1))
            .unwrap_or(started),
        -1.0_f64,
    )));
    let output_cb = Arc::new(move |line: &str| {
        if let Some(percent) = parse_progress(line, source_duration) {
            if let Ok(mut guard) = last_emit.lock() {
                let (prev_time, prev_pct) = *guard;
                let enough_time = prev_time.elapsed() >= Duration::from_millis(50);
                let enough_delta = (percent - prev_pct).abs() >= 0.5;
                if percent < 99.9 && (!enough_time || !enough_delta) {
                    return;
                }
                *guard = (Instant::now(), percent);
            }
            cb_progress(ConversionProgress::new(
                job_id,
                cb_file.clone(),
                percent,
                0,
                1,
            ));
        }
    });

    let run_result = process_runner
        .run(req, cancellation_token, Some(output_cb))
        .await;
    let elapsed = started.elapsed();

    let output = match run_result {
        Ok(out) => out,
        Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
        Err(MelcoraError::Timeout {
            operation,
            timeout_secs,
        }) => {
            error!(
                file = %job.input_file_path.display(),
                operation,
                timeout_secs,
                "Превышено время кодирования файла"
            );
            return Ok(ConversionResult::failure(
                job.id,
                format!("Превышено время ожидания кодирования ({timeout_secs} с)."),
                elapsed,
            ));
        }
        Err(err) => {
            error!(error = %err, file = %job.input_file_path.display(), "Ошибка запуска кодирования");
            return Ok(ConversionResult::failure(job.id, err.to_string(), elapsed));
        }
    };

    if !output.is_success() {
        let error_text = truncate_text(
            &extract_meaningful_error(&output.standard_error),
            MAX_ERROR_TEXT_CHARS,
        );
        return Ok(ConversionResult::failure(
            job.id,
            format!(
                "FFmpeg завершился с кодом {}: {error_text}",
                output.exit_code
            ),
            elapsed,
        ));
    }

    if !crate::portable::output_path::is_nonempty_file(&temp_path) {
        return Ok(ConversionResult::failure(
            job.id,
            format!(
                "FFmpeg завершился без ошибки, но файл результата не создан: {}",
                output_path.display()
            ),
            elapsed,
        ));
    }

    if let Err(err) = reservation.commit(&temp_path) {
        error!(error = %err, path = %output_path.display(), "Не удалось перенести результат");
        return Ok(ConversionResult::failure(
            job.id,
            format!("Не удалось сохранить результат: {err}"),
            elapsed,
        ));
    }

    let _ = temp_guard.disarm();
    on_progress(ConversionProgress::new(job.id, file_name, 100.0, 1, 1));
    Ok(ConversionResult::success(job.id, output_path, elapsed))
}

pub(crate) async fn probe_duration(
    tool_locator: &dyn ToolLocator,
    process_runner: &dyn ProcessRunner,
    input_file: &Path,
    cancellation_token: &CancellationToken,
) -> Result<Duration> {
    let Ok(ffprobe_path) = tool_locator.ffprobe_path() else {
        return Ok(Duration::ZERO);
    };

    let mut req = ProcessRequest::new(
        ffprobe_path,
        vec![
            "-v".to_owned(),
            "error".to_owned(),
            "-show_entries".to_owned(),
            "format=duration".to_owned(),
            "-of".to_owned(),
            "csv=p=0".to_owned(),
            ensure_rooted(input_file),
        ],
    );
    req.timeout = Some(PROBE_TIMEOUT);

    match process_runner
        .run_structured(req, cancellation_token.clone())
        .await
    {
        Ok(res) if res.is_success() => {
            if let Ok(seconds) = res.standard_output.trim().parse::<f64>()
                && seconds.is_finite()
                && seconds > 0.0
            {
                return Ok(Duration::from_secs_f64(seconds));
            }
            Ok(Duration::ZERO)
        }
        Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
        Err(err) => {
            debug!(error = %err, file = %input_file.display(), "Не удалось определить длительность через ffprobe");
            Ok(Duration::ZERO)
        }
        Ok(_) => Ok(Duration::ZERO),
    }
}

/// Определяет кодек первой видеодорожки через `ffprobe` (например, `"h264"` или `"hevc"`).
pub(crate) async fn probe_primary_video_codec(
    tool_locator: &dyn ToolLocator,
    process_runner: &dyn ProcessRunner,
    input_file: &Path,
    cancellation_token: &CancellationToken,
) -> Result<Option<String>> {
    let Ok(ffprobe_path) = tool_locator.ffprobe_path() else {
        return Ok(None);
    };

    let mut req = ProcessRequest::new(
        ffprobe_path,
        vec![
            "-v".to_owned(),
            "error".to_owned(),
            "-select_streams".to_owned(),
            "v:0".to_owned(),
            "-show_entries".to_owned(),
            "stream=codec_name".to_owned(),
            "-of".to_owned(),
            "csv=p=0".to_owned(),
            ensure_rooted(input_file),
        ],
    );
    req.timeout = Some(PROBE_TIMEOUT);

    match process_runner
        .run_structured(req, cancellation_token.clone())
        .await
    {
        Ok(res) if res.is_success() => {
            let codec = res
                .standard_output
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_ascii_lowercase);
            Ok(codec)
        }
        Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
        Err(err) => {
            debug!(error = %err, file = %input_file.display(), "Не удалось определить видеокодек через ffprobe");
            Ok(None)
        }
        Ok(_) => Ok(None),
    }
}
