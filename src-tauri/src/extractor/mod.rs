//! Извлечение потоков из медиаконтейнеров: модели, правила фильтрации,
//! дерево потоков с трёхсостоянийными чекбоксами и форматирование подписей.

pub mod filter;
pub mod formatter;
pub mod tree;

pub use filter::{ExtractorFilterEngine, FilterRuleMap, collect_track_options};
pub use formatter::{
    build_file_caption, format_file_size, format_track_label, get_track_icon_glyph,
    normalize_language, resolve_file_glyph,
};
pub use tree::{ExtractorTreeNode, build_extraction_jobs};

use crate::encoders::ProgressCallback;
use crate::error::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Тип потока внутри медиаконтейнера.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamKind {
    /// Видеопоток.
    Video,
    /// Аудиодорожка.
    Audio,
    /// Дорожка субтитров.
    Subtitle,
    /// Вложение (например, шрифты контейнера MKV).
    Attachment,
}

impl StreamKind {
    /// Возвращает строковый идентификатор типа потока, совместимый с ffprobe.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Subtitle => "subtitle",
            Self::Attachment => "attachment",
        }
    }

    /// Преобразует строковое имя типа потока из ffprobe в [`StreamKind`] без аллокаций.
    #[must_use]
    pub fn from_ffprobe_str(value: &str) -> Option<Self> {
        let trimmed = value.trim();
        if trimmed.eq_ignore_ascii_case("video") {
            Some(Self::Video)
        } else if trimmed.eq_ignore_ascii_case("audio") {
            Some(Self::Audio)
        } else if trimmed.eq_ignore_ascii_case("subtitle") {
            Some(Self::Subtitle)
        } else if trimmed.eq_ignore_ascii_case("attachment") {
            Some(Self::Attachment)
        } else {
            None
        }
    }
}

/// Подробные сведения об отдельном потоке внутри медиафайла.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaStreamInfo {
    /// Абсолютный индекс потока в контейнере.
    pub index: i32,
    /// Тип потока (`video`, `audio`, `subtitle`, `attachment`).
    #[serde(rename = "Type")]
    pub stream_type: String,
    /// Короткое имя кодека.
    pub codec: String,
    /// Полное название кодека.
    pub codec_long_name: String,
    /// Профиль кодека.
    pub profile: String,
    /// Ширина кадра (для видео).
    pub width: u32,
    /// Высота кадра (для видео).
    pub height: u32,
    /// Количество аудиоканалов (для аудио).
    pub channels: u32,
    /// Код языка потока.
    pub language: String,
    /// Имя вложенного файла (для вложений).
    pub filename: String,
    /// Название дорожки из метаданных.
    pub title: String,
}

/// Набор флагов, определяющих состав и способ упаковки извлекаемых потоков.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractionFlags {
    /// Извлекать ли видеопотоки.
    pub extract_video: bool,
    /// Извлекать ли аудиодорожки.
    pub extract_audio: bool,
    /// Извлекать ли субтитры.
    pub extract_subtitles: bool,
    /// Извлекать ли шрифты (вложения).
    pub extract_fonts: bool,
    /// Упаковывать ли извлечённые потоки в контейнеры.
    pub pack_to_containers: bool,
    /// Создавать ли отдельную подпапку для результатов файла.
    pub create_subfolder: bool,
}

impl Default for ExtractionFlags {
    fn default() -> Self {
        Self {
            extract_video: true,
            extract_audio: true,
            extract_subtitles: true,
            extract_fonts: true,
            pack_to_containers: false,
            create_subfolder: true,
        }
    }
}

/// Задание на извлечение потоков из медиаконтейнера.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractionJob {
    /// Уникальный идентификатор задания.
    pub id: Uuid,
    /// Абсолютный путь к исходному файлу.
    pub input_file_path: PathBuf,
    /// Абсолютный путь к каталогу назначения.
    pub output_directory: PathBuf,
    /// Флаги фильтрации и упаковки потоков.
    #[serde(flatten)]
    pub flags: ExtractionFlags,
    /// Абсолютные индексы выбранных пользователем потоков.
    /// `None` означает все потоки включённых типов; `Some(vec![])` — ничего не извлекать.
    pub selected_streams: Option<Vec<i32>>,
    /// Предварительно прочитанные сведения о потоках для пропуска повторного вызова ffprobe.
    pub known_streams: Option<Vec<MediaStreamInfo>>,
}

impl ExtractionJob {
    /// Создаёт новое задание на извлечение потоков.
    #[must_use]
    pub fn create(
        input_file_path: impl Into<PathBuf>,
        output_directory: impl Into<PathBuf>,
        flags: ExtractionFlags,
        selected_streams: Option<Vec<i32>>,
        known_streams: Option<Vec<MediaStreamInfo>>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            input_file_path: input_file_path.into(),
            output_directory: output_directory.into(),
            flags,
            selected_streams,
            known_streams,
        }
    }
}

/// Промежуточный прогресс выполнения задания извлечения потоков.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractionProgress {
    /// Идентификатор задания.
    pub job_id: Uuid,
    /// Имя обрабатываемого файла.
    pub file_name: String,
    /// Процент выполнения (`0.0..=100.0`).
    pub percent_complete: f64,
    /// Количество завершённых заданий.
    pub completed_jobs: usize,
}

/// Результат выполнения задания извлечения потоков.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractionResult {
    /// Идентификатор исходного задания.
    pub job_id: Uuid,
    /// Признак успешного выполнения.
    pub is_success: bool,
    /// Сообщение об ошибке (пустая строка при успехе).
    pub error_message: String,
}

impl ExtractionResult {
    /// Создаёт успешный результат извлечения.
    #[must_use]
    pub fn success(job_id: Uuid) -> Self {
        Self {
            job_id,
            is_success: true,
            error_message: String::new(),
        }
    }

    /// Создаёт результат извлечения с ошибкой.
    #[must_use]
    pub fn failure(job_id: Uuid, error_message: impl Into<String>) -> Self {
        Self {
            job_id,
            is_success: false,
            error_message: error_message.into(),
        }
    }
}

/// Контракт сервиса массового извлечения потоков из медиаконтейнеров.
#[async_trait]
pub trait StreamExtractor: Send + Sync {
    /// Выполняет пакет заданий на извлечение потоков.
    async fn extract(
        &self,
        jobs: Vec<ExtractionJob>,
        on_progress: Option<ProgressCallback<ExtractionProgress>>,
        cancellation_token: CancellationToken,
    ) -> Result<Vec<ExtractionResult>>;

    /// Получает сведения о потоках внутри указанного файла.
    async fn inspect_streams(
        &self,
        file_path: &Path,
        cancellation_token: CancellationToken,
    ) -> Result<Vec<MediaStreamInfo>>;
}
