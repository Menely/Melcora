//! Конвертация изображений через `ImageMagick` (`magick`).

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
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tracing::error;

const SUPPORTED_FORMATS: &[&str] = &["PNG", "JPG", "WEBP", "AVIF", "HEIC", "BMP", "JPEG"];
const ENCODING_TIMEOUT: Duration = Duration::from_secs(15 * 60);

static MAGICK_PROGRESS_REGEX: OnceLock<Option<Regex>> = OnceLock::new();

/// Кодировщик изображений на базе `ImageMagick` CLI.
pub struct ImageMagickEncoder {
    tool_locator: Arc<dyn ToolLocator>,
    process_runner: Arc<dyn ProcessRunner>,
    heic_write_supported: OnceLock<bool>,
}

impl std::fmt::Debug for ImageMagickEncoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageMagickEncoder").finish_non_exhaustive()
    }
}

impl ImageMagickEncoder {
    /// Создаёт новый кодировщик изображений.
    #[must_use]
    pub fn new(tool_locator: Arc<dyn ToolLocator>, process_runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            tool_locator,
            process_runner,
            heic_write_supported: OnceLock::new(),
        }
    }

    /// Строит путь выходного изображения без перезаписи исходника.
    #[must_use]
    pub fn build_output_path(job: &ConversionJob) -> PathBuf {
        let ext = job.target_format.to_ascii_lowercase();
        let overwrite = should_overwrite_existing(&job.encoder_settings);
        let suffix = output_suffix(&job.encoder_settings);
        let candidate = build_output_path_with_suffix(
            &job.output_directory,
            &job.input_file_path,
            &ext,
            suffix,
            overwrite,
        );
        ensure_not_same_as_input(&job.input_file_path, candidate)
    }

    /// Формирует список аргументов для `magick`.
    #[must_use]
    pub fn build_arguments(job: &ConversionJob, output_path: &Path) -> Vec<String> {
        let mut args = vec!["-monitor".to_owned(), ensure_rooted(&job.input_file_path)];
        let upper = job.target_format.to_ascii_uppercase();

        if upper == "PNG" {
            let level = job
                .encoder_settings
                .get("PngCompression")
                .and_then(|s| s.trim().parse::<u8>().ok())
                .filter(|lvl| *lvl <= 9)
                .unwrap_or(6);
            args.push("-define".to_owned());
            args.push(format!("png:compression-level={level}"));
        } else if upper != "BMP"
            && let Some(quality_str) = job.encoder_settings.get("PhotoQuality")
            && let Ok(quality) = quality_str.trim().parse::<u8>()
            && (1..=100).contains(&quality)
        {
            args.push("-quality".to_owned());
            args.push(quality.to_string());
        }

        if upper == "WEBP"
            && job
                .encoder_settings
                .get("IsWebpLossless")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
        {
            args.push("-define".to_owned());
            args.push("webp:lossless=true".to_owned());
        }

        args.push(ensure_rooted(output_path));
        args
    }
}

#[async_trait]
impl MediaEncoder for ImageMagickEncoder {
    fn category(&self) -> EncoderCategory {
        EncoderCategory::Image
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

        let Ok(magick_path) = self.tool_locator.image_magick_path() else {
            return Ok(ConversionResult::failure(
                job.id,
                "ImageMagick не найден. Проверьте наличие папки tools/imagemagick.",
                Duration::ZERO,
            ));
        };

        if job.target_format.eq_ignore_ascii_case("HEIC")
            && !self
                .check_heic_write_support(&magick_path, &cancellation_token)
                .await?
        {
            return Ok(ConversionResult::failure(
                job.id,
                "Установленный ImageMagick поддерживает только чтение HEIC (запись недоступна). Выберите AVIF, WEBP, PNG или JPG.",
                Duration::ZERO,
            ));
        }

        let output_path = Self::build_output_path(&job);
        let reservation = crate::portable::output_path::OutputReservation::acquire(
            output_path,
            crate::should_overwrite_existing(&job.encoder_settings),
        )?;
        let output_path = reservation.path().to_path_buf();
        let temp_path = build_temp_output_path(&output_path);
        let mut temp_guard = TempFileGuard::new(temp_path.clone());
        let args = Self::build_arguments(&job, &temp_path);
        let file_name = job
            .input_file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_owned();

        let started = Instant::now();
        let mut req = ProcessRequest::new(magick_path, args);
        req.timeout = Some(ENCODING_TIMEOUT);

        let last_percent = Arc::new(Mutex::new(-1.0_f64));
        let job_id = job.id;
        let cb_name = file_name.clone();
        let cb_progress = Arc::clone(&on_progress);
        let output_cb = Arc::new(move |line: &str| {
            let Some(percent) = parse_magick_progress(line) else {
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
                error!(file = %job.input_file_path.display(), timeout_secs, "Превышено время конвертации изображения");
                return Ok(ConversionResult::failure(
                    job.id,
                    format!("Превышено время ожидания конвертации ({timeout_secs} с)."),
                    elapsed,
                ));
            }
            Err(err) => return Ok(ConversionResult::failure(job.id, err.to_string(), elapsed)),
        };

        if !output.is_success() {
            return Ok(ConversionResult::failure(
                job.id,
                format!(
                    "ImageMagick завершился с кодом {}: {}",
                    output.exit_code,
                    truncate_text(&output.standard_error, 2000)
                ),
                elapsed,
            ));
        }

        if !crate::portable::output_path::is_nonempty_file(&temp_path) {
            return Ok(ConversionResult::failure(
                job.id,
                format!(
                    "ImageMagick завершился без ошибки, но файл результата не создан: {}",
                    output_path.display()
                ),
                elapsed,
            ));
        }

        if let Err(err) = reservation.commit(&temp_path) {
            error!(error = %err, path = %output_path.display(), "Не удалось сохранить изображение");
            return Ok(ConversionResult::failure(
                job.id,
                format!("Не удалось сохранить изображение: {err}"),
                elapsed,
            ));
        }
        let _ = temp_guard.disarm();

        on_progress(ConversionProgress::new(job.id, file_name, 100.0, 1, 1));
        Ok(ConversionResult::success(job.id, output_path, elapsed))
    }
}

/// Разбирает процент выполнения из строки вывода `magick -monitor` вида ` 45%`.
#[must_use]
pub fn parse_magick_progress(line: &str) -> Option<f64> {
    let regex = MAGICK_PROGRESS_REGEX
        .get_or_init(|| Regex::new(r"^\s*(\d{1,3})%").ok())
        .as_ref()?;

    let caps = regex.captures(line)?;
    let value: f64 = caps.get(1)?.as_str().parse().ok()?;
    Some(value.clamp(0.0, 100.0))
}

impl ImageMagickEncoder {
    async fn check_heic_write_support(
        &self,
        magick_path: &Path,
        cancellation_token: &CancellationToken,
    ) -> Result<bool> {
        if let Some(&cached) = self.heic_write_supported.get() {
            return Ok(cached);
        }

        let mut req =
            ProcessRequest::new(magick_path, vec!["-list".to_owned(), "format".to_owned()]);
        req.timeout = Some(Duration::from_secs(15));
        match self
            .process_runner
            .run(req, cancellation_token.clone(), None)
            .await
        {
            Ok(res) if res.is_success() => {
                let supported = parse_heic_write_support(&res.standard_output);
                let _ = self.heic_write_supported.set(supported);
                Ok(supported)
            }
            Err(MelcoraError::Cancelled) => Err(MelcoraError::Cancelled),
            _ => Ok(true),
        }
    }
}

/// Проверяет по выводу `magick -list format`, поддерживается ли запись формата `HEIC`.
#[must_use]
pub fn parse_heic_write_support(list_format_output: &str) -> bool {
    for line in list_format_output.lines() {
        let mut parts = line.split_whitespace();
        let Some(name_token) = parts.next() else {
            continue;
        };
        let clean_name = name_token.trim_end_matches('*');
        if !clean_name.eq_ignore_ascii_case("HEIC") {
            continue;
        }
        if let Some(mode) = parts.next() {
            return mode.contains('w');
        }
    }
    false
}
