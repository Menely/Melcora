//! Модели, контракт и внешние кодировщики медиафайлов и документов.

pub mod imagemagick;
pub mod libreoffice;
pub mod qaac;

pub use imagemagick::ImageMagickEncoder;
pub use libreoffice::LibreOfficeEncoder;
pub use qaac::QaacEncoder;

use crate::error::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Потокобезопасный обратный вызов для передачи прогресса.
pub type ProgressCallback<T> = Arc<dyn Fn(T) + Send + Sync>;

/// Категория кодировщика.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EncoderCategory {
    /// Аудиокодировщики (FFmpeg, QAAC/ALAC).
    Audio,
    /// Видеокодировщики и упаковщики контейнеров.
    Video,
    /// Кодировщики изображений (ImageMagick).
    Image,
    /// Конвертеры документов (LibreOffice).
    Document,
}

/// Единица задания на конвертацию одного файла.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversionJob {
    /// Уникальный идентификатор задания.
    pub id: Uuid,
    /// Абсолютный путь к исходному файлу.
    pub input_file_path: PathBuf,
    /// Абсолютный путь к каталогу назначения.
    pub output_directory: PathBuf,
    /// Целевой формат кодека или контейнера (например, `"QAAC"`, `"FLAC"`, `"MKV"`).
    pub target_format: String,
    /// Параметры кодирования в виде карты ключ-значение.
    pub encoder_settings: BTreeMap<String, String>,
}

impl ConversionJob {
    /// Создаёт новое задание конвертации с автоматически сгенерированным идентификатором.
    #[must_use]
    pub fn create(
        input_file_path: impl Into<PathBuf>,
        output_directory: impl Into<PathBuf>,
        target_format: impl Into<String>,
        encoder_settings: Option<BTreeMap<String, String>>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            input_file_path: input_file_path.into(),
            output_directory: output_directory.into(),
            target_format: target_format.into(),
            encoder_settings: encoder_settings.unwrap_or_default(),
        }
    }
}

/// Промежуточный отчёт о ходе выполнения задания конвертации.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversionProgress {
    /// Идентификатор текущего задания.
    pub job_id: Uuid,
    /// Имя обрабатываемого файла.
    pub file_name: String,
    /// Процент выполнения в диапазоне `0.0..=100.0`.
    pub percent_complete: f64,
    /// Количество завершённых заданий в очереди.
    pub completed_jobs: usize,
    /// Общее количество заданий в очереди.
    pub total_jobs: usize,
    /// Абсолютный путь к исходному файлу для точного сопоставления со строкой очереди в UI.
    #[serde(default)]
    pub input_file_path: Option<PathBuf>,
    /// Общий монотонный прогресс всей очереди с учётом параллельных потоков (`0.0..=100.0`).
    #[serde(default)]
    pub overall_percent: Option<f64>,
}

impl ConversionProgress {
    /// Создаёт отчёт о прогрессе с безопасным ограничением процента в `0.0..=100.0`.
    #[must_use]
    pub fn new(
        job_id: Uuid,
        file_name: impl Into<String>,
        percent_complete: f64,
        completed_jobs: usize,
        total_jobs: usize,
    ) -> Self {
        let clamped_percent = if percent_complete.is_finite() {
            percent_complete.clamp(0.0, 100.0)
        } else {
            0.0
        };

        Self {
            job_id,
            file_name: file_name.into(),
            percent_complete: clamped_percent,
            completed_jobs,
            total_jobs,
            input_file_path: None,
            overall_percent: None,
        }
    }

    /// Прикрепляет путь к исходному файлу и общий процент очереди.
    #[must_use]
    pub fn with_context(
        mut self,
        input_file_path: impl Into<PathBuf>,
        overall_percent: f64,
    ) -> Self {
        self.input_file_path = Some(input_file_path.into());
        self.overall_percent = Some(if overall_percent.is_finite() {
            overall_percent.clamp(0.0, 100.0)
        } else {
            0.0
        });
        self
    }
}

/// Итоговый результат выполнения одного задания конвертации.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversionResult {
    /// Идентификатор задания.
    pub job_id: Uuid,
    /// Признак успешного завершения операции.
    pub is_success: bool,
    /// Путь к созданному выходному файлу при успехе.
    pub output_file_path: Option<PathBuf>,
    /// Описание ошибки при неуспехе.
    pub error_message: Option<String>,
    /// Длительность выполнения задания.
    pub duration: Duration,
    /// Абсолютный путь к исходному файлу для отображения результата в очереди UI.
    #[serde(default)]
    pub input_file_path: Option<PathBuf>,
}

impl ConversionResult {
    /// Создаёт успешный результат конвертации.
    #[must_use]
    pub fn success(job_id: Uuid, output_file_path: impl Into<PathBuf>, duration: Duration) -> Self {
        Self {
            job_id,
            is_success: true,
            output_file_path: Some(output_file_path.into()),
            error_message: None,
            duration,
            input_file_path: None,
        }
    }

    /// Создаёт результат с ошибкой конвертации.
    #[must_use]
    pub fn failure(job_id: Uuid, error_message: impl Into<String>, duration: Duration) -> Self {
        Self {
            job_id,
            is_success: false,
            output_file_path: None,
            error_message: Some(error_message.into()),
            duration,
            input_file_path: None,
        }
    }

    /// Прикрепляет путь к исходному файлу для привязки результата к строке очереди.
    #[must_use]
    pub fn with_input_path(mut self, input_file_path: impl Into<PathBuf>) -> Self {
        self.input_file_path = Some(input_file_path.into());
        self
    }
}

/// Возвращает `true`, если задание разрешает перезаписывать существующий выходной файл.
#[must_use]
pub fn should_overwrite_existing(settings: &BTreeMap<String, String>) -> bool {
    settings
        .get("overwriteExisting")
        .is_some_and(|val| val.eq_ignore_ascii_case("true"))
}

/// Возвращает очищенный пользовательский суффикс к имени выходного файла.
#[must_use]
pub fn output_suffix(settings: &BTreeMap<String, String>) -> &str {
    settings
        .get("outputSuffix")
        .map(String::as_str)
        .unwrap_or("")
}

/// Контракт всех кодировщиков медиа и документов.
#[async_trait]
pub trait MediaEncoder: Send + Sync {
    /// Категория кодировщика.
    fn category(&self) -> EncoderCategory;

    /// Список целевых форматов, поддерживаемых кодировщиком.
    fn supported_formats(&self) -> &[&'static str];

    /// Проверяет поддержку указанного целевого формата без учёта регистра.
    fn supports(&self, format: &str) -> bool {
        self.supported_formats()
            .iter()
            .any(|item| item.eq_ignore_ascii_case(format))
    }

    /// Асинхронно выполняет кодирование задания.
    async fn encode(
        &self,
        job: ConversionJob,
        on_progress: ProgressCallback<ConversionProgress>,
        cancellation_token: CancellationToken,
    ) -> Result<ConversionResult>;
}
