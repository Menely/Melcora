//! Конвертация документов (`PDF`, `DOCX`, `DOC`) через `LibreOffice` (`soffice`)
//! с изолированным временным профилем и проверкой свежести выходного файла.

use crate::portable::output_path::{
    build_output_path_with_suffix, ensure_directory, ensure_not_same_as_input, ensure_rooted,
    truncate_text,
};
use crate::{
    AppPaths, ConversionJob, ConversionProgress, ConversionResult, EncoderCategory, MediaEncoder,
    MelcoraError, ProcessRequest, ProcessRunner, ProgressCallback, Result, ToolLocator,
    output_suffix, should_overwrite_existing,
};
use async_trait::async_trait;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio_util::sync::CancellationToken;
use tracing::{error, warn};
use url::Url;
use uuid::Uuid;

const SUPPORTED_FORMATS: &[&str] = &["PDF", "DOCX", "DOC"];
const ENCODING_TIMEOUT: Duration = Duration::from_secs(10 * 60);

struct ProfileDirGuard {
    path: PathBuf,
}

impl Drop for ProfileDirGuard {
    fn drop(&mut self) {
        if self.path.exists()
            && let Err(err) = fs::remove_dir_all(&self.path)
        {
            warn!(
                error = %err,
                profile = %self.path.display(),
                "Не удалось удалить временный профиль LibreOffice"
            );
        }
    }
}

/// Конвертер документов на базе `LibreOffice` в headless-режиме.
pub struct LibreOfficeEncoder {
    tool_locator: Arc<dyn ToolLocator>,
    process_runner: Arc<dyn ProcessRunner>,
    app_paths: Arc<dyn AppPaths>,
}

impl std::fmt::Debug for LibreOfficeEncoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibreOfficeEncoder").finish_non_exhaustive()
    }
}

impl LibreOfficeEncoder {
    /// Создаёт новый конвертер документов.
    #[must_use]
    pub fn new(
        tool_locator: Arc<dyn ToolLocator>,
        process_runner: Arc<dyn ProcessRunner>,
        app_paths: Arc<dyn AppPaths>,
    ) -> Self {
        Self {
            tool_locator,
            process_runner,
            app_paths,
        }
    }

    /// Формирует аргументы запуска `soffice` с изолированным профилем и временным каталогом вывода в `temp/`.
    #[must_use]
    pub fn build_arguments(&self, job: &ConversionJob, target_ext: &str) -> (Vec<String>, PathBuf) {
        self.build_arguments_to_dir(job, target_ext, &job.output_directory)
    }

    fn build_arguments_to_dir(
        &self,
        job: &ConversionJob,
        target_ext: &str,
        out_dir: &Path,
    ) -> (Vec<String>, PathBuf) {
        let normalized_ext = normalize_target_ext(target_ext);
        let profile_dir = self
            .app_paths
            .temp_directory()
            .join("LibreOffice")
            .join(Uuid::new_v4().simple().to_string());

        let abs_profile = std::path::absolute(&profile_dir).unwrap_or_else(|_| profile_dir.clone());
        let profile_uri = Url::from_file_path(&abs_profile)
            .map(|u| u.to_string())
            .unwrap_or_else(|()| format!("file:///{}", abs_profile.to_string_lossy()));

        let args = vec![
            format!("-env:UserInstallation={profile_uri}"),
            "--headless".to_owned(),
            "--nologo".to_owned(),
            "--nodefault".to_owned(),
            "--nolockcheck".to_owned(),
            "--norestore".to_owned(),
            "--convert-to".to_owned(),
            normalized_ext.to_owned(),
            "--outdir".to_owned(),
            ensure_rooted(out_dir),
            ensure_rooted(&job.input_file_path),
        ];

        (args, profile_dir)
    }
}

#[async_trait]
impl MediaEncoder for LibreOfficeEncoder {
    fn category(&self) -> EncoderCategory {
        EncoderCategory::Document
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

        let Ok(soffice_path) = self.tool_locator.libre_office_path() else {
            return Ok(ConversionResult::failure(
                job.id,
                "LibreOffice не найден. Установите его или поместите в папку tools/libreoffice.",
                Duration::ZERO,
            ));
        };

        let target_ext = normalize_target_ext(&job.target_format);
        let overwrite = should_overwrite_existing(&job.encoder_settings);
        let suffix = output_suffix(&job.encoder_settings);
        let final_path = ensure_not_same_as_input(
            &job.input_file_path,
            build_output_path_with_suffix(
                &job.output_directory,
                &job.input_file_path,
                target_ext,
                suffix,
                overwrite,
            ),
        );

        let staging_dir = self
            .app_paths
            .temp_directory()
            .join("LibreOfficeOut")
            .join(Uuid::new_v4().simple().to_string());
        if let Err(err) = ensure_directory(&staging_dir) {
            return Ok(ConversionResult::failure(
                job.id,
                err.to_string(),
                Duration::ZERO,
            ));
        }
        let _staging_guard = ProfileDirGuard {
            path: staging_dir.clone(),
        };

        let stem = job
            .input_file_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("document");
        let staged_expected_path = staging_dir.join(format!("{stem}.{target_ext}"));

        let (args, profile_dir) = self.build_arguments_to_dir(&job, target_ext, &staging_dir);
        let _profile_guard = ProfileDirGuard { path: profile_dir };

        let file_name = job
            .input_file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("document")
            .to_owned();

        let operation_start = SystemTime::now();
        let started = Instant::now();

        let mut req = ProcessRequest::new(soffice_path, args);
        req.timeout = Some(ENCODING_TIMEOUT);

        let proc_result = self.process_runner.run(req, cancellation_token, None).await;
        let elapsed = started.elapsed();

        let output = match proc_result {
            Ok(out) => out,
            Err(MelcoraError::Cancelled) => return Err(MelcoraError::Cancelled),
            Err(MelcoraError::Timeout { timeout_secs, .. }) => {
                error!(file = %job.input_file_path.display(), timeout_secs, "Превышено время конвертации документа");
                return Ok(ConversionResult::failure(
                    job.id,
                    format!("Превышено время ожидания конвертации документа ({timeout_secs} с)."),
                    elapsed,
                ));
            }
            Err(err) => return Ok(ConversionResult::failure(job.id, err.to_string(), elapsed)),
        };

        if !output.is_success() {
            return Ok(ConversionResult::failure(
                job.id,
                format!(
                    "LibreOffice завершился с кодом {}: {}",
                    output.exit_code,
                    truncate_text(&output.standard_error, 2000)
                ),
                elapsed,
            ));
        }

        let Some(staged_file) =
            find_staged_output(&staged_expected_path, target_ext, operation_start)
        else {
            return Ok(ConversionResult::failure(
                job.id,
                "LibreOffice завершился без ошибки, но файл результата не создан. \
                 Проверьте, не запущен ли LibreOffice в фоне (зависший профиль блокирует конвертацию).",
                elapsed,
            ));
        };

        if let Err(err) = move_staged_file(&staged_file, &final_path) {
            error!(
                error = %err,
                from = %staged_file.display(),
                to = %final_path.display(),
                "Не удалось перенести сконвертированный документ"
            );
            return Ok(ConversionResult::failure(
                job.id,
                format!("Не удалось сохранить документ: {err}"),
                elapsed,
            ));
        }

        on_progress(ConversionProgress::new(job.id, file_name, 100.0, 1, 1));
        Ok(ConversionResult::success(job.id, final_path, elapsed))
    }
}

fn normalize_target_ext(raw: &str) -> &'static str {
    let trimmed = raw.trim().trim_start_matches('.');
    if trimmed.eq_ignore_ascii_case("docx") {
        "docx"
    } else if trimmed.eq_ignore_ascii_case("doc") {
        "doc"
    } else {
        "pdf"
    }
}

fn find_staged_output(
    expected_path: &Path,
    target_ext: &str,
    operation_start: SystemTime,
) -> Option<PathBuf> {
    if is_fresh_file(expected_path, operation_start) {
        return Some(expected_path.to_path_buf());
    }

    let dir = expected_path.parent()?;
    let stem = expected_path.file_stem()?.to_str()?;
    let entries = fs::read_dir(dir).ok()?;

    for entry in entries.flatten() {
        let path = entry.path();
        let matches_stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(stem));
        let matches_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(target_ext));
        if matches_stem && matches_ext && is_fresh_file(&path, operation_start) {
            return Some(path);
        }
    }

    None
}

fn move_staged_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    if fs::rename(source, destination).is_ok() {
        return Ok(());
    }
    // Если temp/ и каталог назначения находятся на разных дисках/ФС, копируем и удаляем временный файл.
    fs::copy(source, destination)?;
    let _ = fs::remove_file(source);
    Ok(())
}

fn is_fresh_file(path: &Path, operation_start: SystemTime) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }

    let Ok(modified) = meta.modified() else {
        return false;
    };

    let threshold = operation_start
        .checked_sub(Duration::from_secs(2))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    modified >= threshold
}
