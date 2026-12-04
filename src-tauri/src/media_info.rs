//! Модели и контракт детального анализа структуры медиафайла (`ffprobe`).

use crate::error::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// Подробное описание видеопотока из отчёта MediaInfo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaInfoVideoStream {
    /// Индекс потока в контейнере.
    pub index: i32,
    /// Короткое имя кодека.
    pub codec: String,
    /// Полное название кодека.
    pub codec_long_name: String,
    /// Разрешение кадра (например, `"1920x1080"`).
    pub resolution: String,
    /// Соотношение сторон.
    pub aspect_ratio: String,
    /// Частота кадров (например, `"23.98 FPS"`).
    pub fps: String,
    /// Форматированный битрейт.
    pub bitrate_formatted: String,
    /// Формат пикселей.
    pub pixel_format: String,
    /// Цветовое пространство.
    pub color_space: String,
    /// Динамический диапазон (`"SDR"`, `"HDR10"`, `"HLG"`).
    pub dynamic_range: String,
}

/// Подробное описание аудиопотока из отчёта MediaInfo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaInfoAudioStream {
    /// Индекс потока в контейнере.
    pub index: i32,
    /// Короткое имя кодека.
    pub codec: String,
    /// Полное название кодека.
    pub codec_long_name: String,
    /// Форматированное число каналов (например, `"5.1"` или `"Стерео"`).
    pub channels_formatted: String,
    /// Форматированная частота дискретизации (например, `"48000 Гц"`).
    pub sample_rate_formatted: String,
    /// Форматированный битрейт.
    pub bitrate_formatted: String,
    /// Язык дорожки.
    pub language: String,
    /// Заголовок дорожки.
    pub title: String,
}

/// Описание потока субтитров из отчёта MediaInfo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaInfoSubtitleStream {
    /// Индекс потока в контейнере.
    pub index: i32,
    /// Имя кодека.
    pub codec: String,
    /// Язык субтитров.
    pub language: String,
    /// Название дорожки.
    pub title: String,
}

/// Полный структурированный отчёт анализа медиафайла.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaInfoDetails {
    /// Полный путь к проанализированному файлу.
    pub file_path: String,
    /// Имя файла с расширением.
    pub file_name: String,
    /// Форматированный размер файла.
    pub file_size_formatted: String,
    /// Название формата контейнера.
    pub format_name: String,
    /// Форматированная длительность.
    pub duration_formatted: String,
    /// Форматированный общий битрейт контейнера.
    pub overall_bitrate_formatted: String,
    /// Список видеопотоков.
    pub video_streams: Vec<MediaInfoVideoStream>,
    /// Список аудиопотоков.
    pub audio_streams: Vec<MediaInfoAudioStream>,
    /// Список дорожек субтитров.
    pub subtitle_streams: Vec<MediaInfoSubtitleStream>,
    /// Исходный JSON-отчёт от ffprobe в отформатированном виде.
    pub raw_json_report: String,
    /// Сформированный текстовый отчёт для чтения и копирования.
    pub formatted_text_report: String,
}

/// Контракт глубокого анализа структуры медиафайла через `ffprobe`.
#[async_trait]
pub trait MediaProbe: Send + Sync {
    /// Анализирует медиафайл и возвращает подробный отчёт.
    async fn analyze(
        &self,
        file_path: &Path,
        cancellation_token: CancellationToken,
    ) -> Result<MediaInfoDetails>;
}
