//! Загрузчик медиаконтента на базе `yt-dlp`: модели форматов, группировка,
//! нормализация языков, разбор манифестов и подготовка флагов запуска.

pub mod flags;
pub mod grouping;
pub mod manifest;
pub mod netrc;
pub mod parser;
pub mod ytdlp;

pub use flags::{
    DownloadFlagsOptions, audio_format_arg, build_download_flags, build_extra_flags,
    estimate_total_size_mb, format_download_progress, resolve_browser_name,
};
pub use grouping::{
    GroupedMediaFormats, audio_track_group_key, audio_track_name, group_formats,
    normalize_language_code, parse_quality_for_sort, video_quality_label,
};
pub use netrc::write_netrc;
pub use ytdlp::YtdlpDownloader;

use crate::encoders::ProgressCallback;
use crate::error::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[inline]
fn starts_with_ignore_ascii_case(value: &str, prefix: &[u8]) -> bool {
    value
        .as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Описание отдельного формата медиа, доступного для загрузки через yt-dlp.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VideoFormat {
    /// Идентификатор формата yt-dlp.
    pub format_id: String,
    /// Расширение контейнера (`mp4`, `webm`, `m4a` и т.д.).
    pub extension: String,
    /// Разрешение видео (или `"Audio"` для аудиодорожек).
    pub resolution: String,
    /// Форматированный размер файла.
    pub file_size: String,
    /// Видеокодек (или `"none"`).
    pub video_codec: String,
    /// Аудиокодек (или `"none"`).
    pub audio_codec: String,
    /// Частота кадров.
    pub fps: String,
    /// Примечание yt-dlp или метка из манифеста.
    pub note: String,
    /// Статус аудиодорожки (`"Built-in audio"` / `"Will merge audio"`).
    pub audio_status: String,
    /// Динамический диапазон (`"SDR"`, `"HDR"`).
    pub hdr: String,
    /// Форматированный битрейт.
    pub bitrate: String,
    /// Код языка дорожки.
    pub language: String,
}

/// Группа форматов одного качества или разделитель категорий для интерфейса загрузчика.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VideoFormatGroup {
    /// Подпись качества или заголовок разделителя.
    pub quality: String,
    /// Признак визуального разделителя вместо строки с форматами.
    pub is_separator: bool,
    /// Доступные варианты контейнеров/кодеков в этой группе.
    pub formats: Vec<VideoFormat>,
    /// Индекс выбранного формата внутри `formats`.
    pub selected_index: Option<usize>,
    /// Отмечена ли группа пользователем для скачивания.
    pub is_selected: bool,
}

impl VideoFormatGroup {
    /// Группирует форматы, сортируя русские аудиодорожки первыми при `prefer_m4a`,
    /// и выбирает формат по умолчанию (`m4a` для аудио, `mp4` для видео).
    #[must_use]
    pub fn new(quality: impl Into<String>, formats: Vec<VideoFormat>, prefer_m4a: bool) -> Self {
        let mut sorted = formats;
        if prefer_m4a {
            sorted.sort_by_key(|f| Reverse(starts_with_ignore_ascii_case(&f.language, b"ru")));
        }

        let selected_index = if prefer_m4a {
            sorted
                .iter()
                .position(|f| starts_with_ignore_ascii_case(&f.language, b"ru"))
                .or_else(|| {
                    sorted
                        .iter()
                        .position(|f| f.extension.eq_ignore_ascii_case("m4a"))
                })
                .or_else(|| (!sorted.is_empty()).then_some(0))
        } else {
            sorted
                .iter()
                .position(|f| f.extension.eq_ignore_ascii_case("mp4"))
                .or_else(|| (!sorted.is_empty()).then_some(0))
        };

        Self {
            quality: quality.into(),
            is_separator: false,
            formats: sorted,
            selected_index,
            is_selected: false,
        }
    }

    /// Создаёт визуальный разделитель категорий в списке форматов.
    #[must_use]
    pub fn separator(title: impl Into<String>) -> Self {
        Self {
            quality: title.into(),
            is_separator: true,
            formats: Vec::new(),
            selected_index: None,
            is_selected: false,
        }
    }

    /// Возвращает текущий выбранный формат группы.
    #[must_use]
    pub fn selected_format(&self) -> Option<&VideoFormat> {
        self.selected_index.and_then(|idx| self.formats.get(idx))
    }
}

/// Описание дорожки субтитров, доступной для загрузки через yt-dlp.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SubtitleFormat {
    /// Код языка (`ru`, `en` и т.д.).
    pub language_code: String,
    /// Отображаемое название языка/дорожки.
    pub name: String,
    /// Расширение субтитров (`srt`, `vtt`, `ass`).
    pub ext: String,
    /// Признак автоматически сгенерированных субтитров.
    pub is_auto_generated: bool,
}

/// Группа форматов субтитров одного языка с выбором приоритетного расширения.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SubtitleFormatGroup {
    /// Код языка группы.
    pub language_code: String,
    /// Отсортированные варианты субтитров (сначала `srt`, затем `vtt`).
    pub formats: Vec<SubtitleFormat>,
    /// Индекс выбранного формата.
    pub selected_index: Option<usize>,
    /// Выбрана ли дорожка для загрузки.
    pub is_selected: bool,
}

impl SubtitleFormatGroup {
    /// Создаёт группу субтитров, отдавая приоритет `srt`, затем `vtt`.
    #[must_use]
    pub fn new(language_code: impl Into<String>, formats: Vec<SubtitleFormat>) -> Self {
        let mut sorted = formats;
        sorted.sort_by_key(|f| {
            let is_srt = f.ext.eq_ignore_ascii_case("srt");
            let is_vtt = f.ext.eq_ignore_ascii_case("vtt");
            (Reverse(is_srt || is_vtt), Reverse(is_srt))
        });

        let selected_index = sorted
            .iter()
            .position(|f| f.ext.eq_ignore_ascii_case("srt"))
            .or_else(|| {
                sorted
                    .iter()
                    .position(|f| f.ext.eq_ignore_ascii_case("vtt"))
            })
            .or_else(|| (!sorted.is_empty()).then_some(0));

        Self {
            language_code: language_code.into(),
            formats: sorted,
            selected_index,
            is_selected: false,
        }
    }

    /// Возвращает текущий выбранный формат субтитров.
    #[must_use]
    pub fn selected_format(&self) -> Option<&SubtitleFormat> {
        self.selected_index.and_then(|idx| self.formats.get(idx))
    }
}

/// Сводные метаданные ролика, полученные от yt-dlp и обогащённые по манифесту.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VideoMetadata {
    /// Идентификатор ролика.
    pub id: String,
    /// Заголовок ролика.
    pub title: String,
    /// Название канала или домен источника.
    pub channel: String,
    /// Количество просмотров (строковое представление).
    pub view_count: String,
    /// Форматированная длительность.
    pub duration: String,
    /// URL обложки ролика.
    pub thumbnail_url: String,
    /// Доступные форматы видео и аудио.
    pub formats: Vec<VideoFormat>,
    /// Доступные дорожки субтитров.
    pub subtitles: Vec<SubtitleFormat>,
}

/// Прогресс загрузки медиаконтента через yt-dlp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DownloadProgress {
    /// Процент загрузки (`0.0..=100.0`).
    pub percent: f64,
    /// Скорость загрузки (например, `"4.5MiB/s"`).
    pub speed: String,
    /// Оценка оставшегося времени (например, `"00:12"` или `"--"`).
    pub eta: String,
    /// Общий размер файла в виде строки.
    pub total_size: String,
    /// Исходная строка статуса yt-dlp.
    pub status_line: String,
}

impl Default for DownloadProgress {
    fn default() -> Self {
        Self {
            percent: 0.0,
            speed: String::new(),
            eta: "--".to_owned(),
            total_size: String::new(),
            status_line: String::new(),
        }
    }
}

/// Параметры загрузки медиаконтента через [`MediaDownloader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    /// Адрес страницы с видео или потокового манифеста.
    pub url: String,
    /// Каталог сохранения загруженных файлов.
    pub output_directory: PathBuf,
    /// Селектор формата для yt-dlp (`-f`), например `"bestvideo+bestaudio/best"`.
    pub format_selector: String,
    /// Целевой формат конвертации аудио (`-x --audio-format`), если требуется.
    pub audio_convert_format: Option<String>,
    /// Дополнительные флаги yt-dlp (например, cookies или netrc).
    pub extra_flags: Option<String>,
}

/// Контракт сервиса загрузки медиаконтента и получения метаданных.
#[async_trait]
pub trait MediaDownloader: Send + Sync {
    /// Загружает медиаконтент по параметрам [`DownloadRequest`].
    async fn download(
        &self,
        request: DownloadRequest,
        on_progress: ProgressCallback<DownloadProgress>,
        cancellation_token: CancellationToken,
    ) -> Result<()>;

    /// Получает метаданные о ролике и доступных форматах.
    async fn fetch_info(
        &self,
        url: &str,
        extra_flags: Option<&str>,
        cancellation_token: CancellationToken,
    ) -> Result<VideoMetadata>;
}
