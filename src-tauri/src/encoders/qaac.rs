//! Кодирование аудио в форматы `QAAC` и `ALAC` через `qaac64` и `refalac64`.

use crate::ffmpeg::audio::is_valid_bitrate;
use crate::ffmpeg::runner_base::run_ffmpeg_job;
use crate::portable::output_path::{
    TempFileGuard, build_output_path_with_suffix, build_temp_output_path, ensure_directory,
    ensure_not_same_as_input, ensure_rooted, truncate_text,
};
use crate::{
    ConversionJob, ConversionProgress, ConversionResult, EncoderCategory, MediaEncoder,
    MelcoraError, ProcessRequest, ProcessRunner, ProgressCallback, Result, ToolLocator,
    output_suffix, should_overwrite_existing,
};
use async_trait::async_trait;
use regex::Regex;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tracing::{error, warn};

const SUPPORTED_FORMATS: &[&str] = &["AAC", "QAAC", "ALAC"];
const ENCODING_TIMEOUT: Duration = Duration::from_secs(2 * 3600);

static QAAC_PROGRESS_REGEX: OnceLock<Option<Regex>> = OnceLock::new();

/// Кодировщик аудиоформатов AAC (`qaac64`) и ALAC (`refalac64`).
pub struct QaacEncoder {
    tool_locator: Arc<dyn ToolLocator>,
    process_runner: Arc<dyn ProcessRunner>,
}

impl std::fmt::Debug for QaacEncoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QaacEncoder").finish_non_exhaustive()
    }
}

impl QaacEncoder {
    /// Создаёт новый кодировщик QAAC/ALAC.
    #[must_use]
    pub fn new(tool_locator: Arc<dyn ToolLocator>, process_runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            tool_locator,
            process_runner,
        }
    }

    /// Проверяет, требуется ли предварительное декодирование входного файла во временный WAV
    /// перед передачей в `qaac64` или `refalac64`.
    #[must_use]
    pub fn needs_wav_predecode(input_path: &Path, is_alac: bool) -> bool {
        let ext = input_path
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase);
        let Some(ext) = ext.as_deref() else {
            return true;
        };

        if is_alac {
            !matches!(ext, "wav" | "wave" | "aiff" | "aif" | "aifc" | "caf")
        } else {
            !matches!(
                ext,
                "wav" | "wave" | "aiff" | "aif" | "aifc" | "caf" | "mp3"
            )
        }
    }

    /// Формирует список аргументов `qaac64`/`refalac64` для указанного входного и выходного пути.
    #[must_use]
    pub fn build_arguments_for_paths(
        job: &ConversionJob,
        input_path: &Path,
        output_path: &Path,
        is_alac: bool,
    ) -> Vec<String> {
        let mut args = Vec::new();
        if !is_alac {
            args.push("--tvbr".to_owned());
            args.push(resolve_vbr_quality(&job.encoder_settings));
            args.push("--quality".to_owned());
            args.push("2".to_owned());
        }

        // Разделитель `--` не применяется, так как все опции (включая `-o`) идут после входа,
        // а пути передаются в абсолютном виде.
        args.push(ensure_rooted(input_path));
        args.push("-o".to_owned());
        args.push(ensure_rooted(output_path));
        args
    }

    /// Формирует список аргументов `qaac64`/`refalac64`.
    #[must_use]
    pub fn build_arguments(job: &ConversionJob, output_path: &Path, is_alac: bool) -> Vec<String> {
        Self::build_arguments_for_paths(job, &job.input_file_path, output_path, is_alac)
    }
}

#[async_trait]
impl MediaEncoder for QaacEncoder {
    fn category(&self) -> EncoderCategory {
        EncoderCategory::Audio
    }

    fn supported_formats(&self) -> &[&'static str] {
        SUPPORTED_FORMATS
    }

    async fn encode(
        &self,
        job: ConversionJob,
        on_progress: ProgressCallback<ConversionProgress>,
        cancellation_token: CancellationToken,
    ) -> Result<ConversionResult> {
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

        let is_alac = job.target_format.eq_ignore_ascii_case("ALAC");
        let prefer_ffmpeg_aac = !is_alac
            && job
                .encoder_settings
                .get("aacEncoder")
                .is_some_and(|val| val.eq_ignore_ascii_case("ffmpeg"));
        if prefer_ffmpeg_aac {
            return run_ffmpeg_job(
                self.tool_locator.as_ref(),
                self.process_runner.as_ref(),
                job,
                on_progress,
                cancellation_token,
                build_m4a_output_path,
                move |j, out| build_ffmpeg_m4a_arguments(j, out, false, true),
            )
            .await;
        }

        let encoder_path = match if is_alac {
            self.tool_locator.refalac_path()
        } else {
            self.tool_locator.qaac_path()
        } {
            Ok(path) => path,
            Err(_) => {
                let fallback_name = if is_alac { "FFmpeg ALAC" } else { "FFmpeg AAC" };
                let missing_bin = if is_alac { "refalac64" } else { "qaac64" };
                warn!(
                    file = %job.input_file_path.display(),
                    "{missing_bin} не найден — используется откат на {fallback_name}"
                );
                return run_ffmpeg_job(
                    self.tool_locator.as_ref(),
                    self.process_runner.as_ref(),
                    job,
                    on_progress,
                    cancellation_token,
                    build_m4a_output_path,
                    move |j, out| build_ffmpeg_m4a_arguments(j, out, is_alac, true),
                )
                .await;
            }
        };

        let overwrite = should_overwrite_existing(&job.encoder_settings);
        let suffix = output_suffix(&job.encoder_settings);
        let output_path: PathBuf = ensure_not_same_as_input(
            &job.input_file_path,
            build_output_path_with_suffix(
                &job.output_directory,
                &job.input_file_path,
                "m4a",
                suffix,
                overwrite,
            ),
        );
        let reservation = crate::portable::output_path::OutputReservation::acquire(
            output_path,
            crate::should_overwrite_existing(&job.encoder_settings),
        )?;
        let output_path = reservation.path().to_path_buf();
        let temp_output_path = build_temp_output_path(&output_path);
        let mut temp_output_guard = TempFileGuard::new(temp_output_path.clone());

        let started = Instant::now();
        let (_predecode_guard, effective_input) =
            if Self::needs_wav_predecode(&job.input_file_path, is_alac) {
                match predecode_to_wav(
                    self.tool_locator.as_ref(),
                    self.process_runner.as_ref(),
                    &job.input_file_path,
                    &output_path,
                    &cancellation_token,
                )
                .await
                {
                    Ok((guard, wav_path)) => (Some(guard), wav_path),
                    Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
                    Err(err) => {
                        return Ok(ConversionResult::failure(
                            job.id,
                            err.to_string(),
                            started.elapsed(),
                        ));
                    }
                }
            } else {
                (None, job.input_file_path.clone())
            };

        let args =
            Self::build_arguments_for_paths(&job, &effective_input, &temp_output_path, is_alac);
        let file_name = job
            .input_file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("audio")
            .to_owned();

        let mut req = ProcessRequest::new(encoder_path, args);
        req.timeout = Some(ENCODING_TIMEOUT);

        let last_percent = Arc::new(Mutex::new(-1.0_f64));
        let job_id = job.id;
        let cb_name = file_name.clone();
        let cb_progress = Arc::clone(&on_progress);
        let output_cb = Arc::new(move |line: &str| {
            let Some(percent) = parse_qaac_progress(line) else {
                return;
            };
            if let Ok(mut guard) = last_percent.lock() {
                if percent <= *guard {
                    return;
                }
                *guard = percent;
            }
            cb_progress(ConversionProgress::new(
                job_id,
                cb_name.clone(),
                percent,
                0,
                1,
            ));
        });

        let proc_result = self
            .process_runner
            .run(req, cancellation_token, Some(output_cb))
            .await;
        let elapsed = started.elapsed();

        let output = match proc_result {
            Ok(out) => out,
            Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
            Err(MelcoraError::Timeout { timeout_secs, .. }) => {
                error!(file = %job.input_file_path.display(), timeout_secs, "Превышено время кодирования QAAC");
                return Ok(ConversionResult::failure(
                    job.id,
                    format!("Превышено время ожидания кодирования ({timeout_secs} с)."),
                    elapsed,
                ));
            }
            Err(err) => {
                return Ok(ConversionResult::failure(job.id, err.to_string(), elapsed));
            }
        };

        if !output.is_success() {
            return Ok(ConversionResult::failure(
                job.id,
                format!(
                    "QAAC завершился с кодом {}: {}",
                    output.exit_code,
                    truncate_text(&output.standard_error, 2000)
                ),
                elapsed,
            ));
        }

        if !crate::portable::output_path::is_nonempty_file(&temp_output_path) {
            return Ok(ConversionResult::failure(
                job.id,
                format!(
                    "QAAC завершился без ошибки, но файл результата не создан: {}",
                    output_path.display()
                ),
                elapsed,
            ));
        }

        if let Err(err) = reservation.commit(&temp_output_path) {
            error!(error = %err, path = %output_path.display(), "Не удалось сохранить результат QAAC");
            return Ok(ConversionResult::failure(
                job.id,
                format!("Не удалось сохранить результат: {err}"),
                elapsed,
            ));
        }
        let _ = temp_output_guard.disarm();

        on_progress(ConversionProgress::new(job.id, file_name, 100.0, 1, 1));
        Ok(ConversionResult::success(job.id, output_path, elapsed))
    }
}

async fn predecode_to_wav(
    tool_locator: &dyn ToolLocator,
    process_runner: &dyn ProcessRunner,
    input_path: &Path,
    output_path: &Path,
    cancellation_token: &CancellationToken,
) -> Result<(TempFileGuard, PathBuf)> {
    let ffmpeg_path = tool_locator.ffmpeg_path().map_err(|_| {
        MelcoraError::InvalidInput(
            "Для кодирования этого аудиоформата через QAAC/ALAC требуется FFmpeg (папка tools/ffmpeg)."
                .to_owned(),
        )
    })?;
    let temp_wav = build_temp_output_path(&output_path.with_extension("wav"));
    let guard = TempFileGuard::new(temp_wav.clone());

    let mut req = ProcessRequest::new(
        ffmpeg_path,
        vec![
            "-nostdin".to_owned(),
            "-hide_banner".to_owned(),
            "-loglevel".to_owned(),
            "error".to_owned(),
            "-y".to_owned(),
            "-i".to_owned(),
            ensure_rooted(input_path),
            "-vn".to_owned(),
            "-acodec".to_owned(),
            "pcm_s24le".to_owned(),
            ensure_rooted(&temp_wav),
        ],
    );
    req.timeout = Some(ENCODING_TIMEOUT);

    let output = process_runner
        .run(req, cancellation_token.clone(), None)
        .await?;
    if !output.is_success() || !temp_wav.is_file() {
        return Err(MelcoraError::ProcessFailed {
            executable: "ffmpeg".to_owned(),
            exit_code: Some(output.exit_code),
            message: format!(
                "Не удалось подготовить WAV для QAAC/ALAC: {}",
                truncate_text(&output.standard_error, 800)
            ),
        });
    }

    Ok((guard, temp_wav))
}

fn build_m4a_output_path(job: &ConversionJob) -> PathBuf {
    let overwrite = should_overwrite_existing(&job.encoder_settings);
    let suffix = output_suffix(&job.encoder_settings);
    build_output_path_with_suffix(
        &job.output_directory,
        &job.input_file_path,
        "m4a",
        suffix,
        overwrite,
    )
}

fn build_ffmpeg_m4a_arguments(
    job: &ConversionJob,
    output_path: &Path,
    is_alac: bool,
    prefer_bitrate: bool,
) -> Vec<String> {
    let mut args = vec![
        "-nostdin".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-stats".to_owned(),
        "-y".to_owned(),
        "-i".to_owned(),
        ensure_rooted(&job.input_file_path),
        "-vn".to_owned(),
    ];

    if is_alac {
        args.extend(["-acodec".to_owned(), "alac".to_owned()]);
    } else {
        let bitrate = resolve_ffmpeg_aac_bitrate(&job.encoder_settings, prefer_bitrate);
        args.extend([
            "-acodec".to_owned(),
            "aac".to_owned(),
            "-b:a".to_owned(),
            bitrate,
        ]);
    }

    args.push(ensure_rooted(output_path));
    args
}

fn resolve_ffmpeg_aac_bitrate(settings: &BTreeMap<String, String>, prefer_bitrate: bool) -> String {
    if prefer_bitrate
        && let Some(br) = settings.get("bitrate").map(|value| value.trim())
        && is_valid_bitrate(br)
    {
        return br.to_owned();
    }

    match resolve_vbr_quality(settings).as_str() {
        "109" => "192k".to_owned(),
        "112" => "256k".to_owned(),
        _ => "320k".to_owned(),
    }
}

fn resolve_vbr_quality(settings: &BTreeMap<String, String>) -> String {
    let Some(quality) = settings.get("quality").map(|s| s.trim()) else {
        return "127".to_owned();
    };
    if quality.is_empty() {
        return "127".to_owned();
    }

    let mut parts = quality.split_whitespace();
    let Some(first) = parts.next() else {
        return "127".to_owned();
    };
    if !first.eq_ignore_ascii_case("VBR") {
        return "127".to_owned();
    }

    let number_str = parts.next_back().unwrap_or(first);
    match number_str.parse::<i32>() {
        Ok(val) => val.clamp(0, 254).to_string(),
        Err(_) => "127".to_owned(),
    }
}

/// Разбирает процент выполнения из строки вывода `qaac` вида `[ 12.3%]`.
#[must_use]
pub fn parse_qaac_progress(line: &str) -> Option<f64> {
    let regex = QAAC_PROGRESS_REGEX
        .get_or_init(|| Regex::new(r"^\s*\[\s*(\d{1,3}(?:[.,]\d+)?)\s*%\]").ok())
        .as_ref()?;

    let caps = regex.captures(line)?;
    let raw = caps.get(1)?.as_str().replace(',', ".");
    let value: f64 = raw.parse().ok()?;
    Some(value.clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_aac_fallback_uses_explicit_bitrate_when_preferred() {
        let mut settings = BTreeMap::new();
        settings.insert("bitrate".to_owned(), "256k".to_owned());
        settings.insert("quality".to_owned(), "VBR 127".to_owned());

        let job = ConversionJob::create(
            Path::new("track.flac"),
            Path::new("out"),
            "QAAC",
            Some(settings),
        );
        let args = build_ffmpeg_m4a_arguments(&job, Path::new("out/track.m4a"), false, true);
        assert!(args.windows(2).any(|w| w == ["-acodec", "aac"]));
        assert!(args.windows(2).any(|w| w == ["-b:a", "256k"]));
    }

    #[test]
    fn ffmpeg_aac_fallback_maps_vbr_when_bitrate_not_preferred() {
        let mut settings = BTreeMap::new();
        settings.insert("bitrate".to_owned(), "192k".to_owned());
        settings.insert("quality".to_owned(), "VBR 127".to_owned());

        let job = ConversionJob::create(
            Path::new("track.flac"),
            Path::new("out"),
            "QAAC",
            Some(settings),
        );
        let args = build_ffmpeg_m4a_arguments(&job, Path::new("out/track.m4a"), false, false);
        assert!(args.windows(2).any(|w| w == ["-b:a", "320k"]));
    }

    #[test]
    fn ffmpeg_alac_fallback_uses_alac_codec() {
        let job = ConversionJob::create(Path::new("track.wav"), Path::new("out"), "ALAC", None);
        let args = build_ffmpeg_m4a_arguments(&job, Path::new("out/track.m4a"), true, true);
        assert!(args.windows(2).any(|w| w == ["-acodec", "alac"]));
        assert!(!args.iter().any(|a| a == "-b:a"));
    }
}
