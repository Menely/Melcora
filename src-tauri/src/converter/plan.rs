//! Классификация входных файлов и построение плана пакетной конвертации.

use crate::ConversionJob;
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const VIDEO_FORMATS: &[&str] = &["MKV", "MP4", "MOV", "WebM", "AVI", "M4V", "TS"];
const VIDEO_AUDIO_FORMATS: &[&str] = &["AAC", "OPUS", "MP3", "AC3", "EAC3", "FLAC"];
const VIDEO_SUBTITLE_FORMATS: &[&str] = &["SRT", "ASS", "WebVTT", "MOV_TEXT"];
const AUDIO_FORMATS: &[&str] = &["AAC", "WAV", "FLAC", "OPUS", "MP3", "ALAC", "AC3", "EAC3"];
const DOCUMENT_FORMATS: &[&str] = &["PDF", "DOCX", "DOC"];
const PHOTO_FORMATS: &[&str] = &["PNG", "JPG", "WEBP", "AVIF", "HEIC", "BMP", "JPEG"];
const QAAC_QUALITIES: &[&str] = &["VBR 109", "VBR 112", "VBR 127"];
const WAV_BIT_DEPTHS: &[&str] = &["16-bit", "24-bit", "32-bit Float"];
const FLAC_COMPRESSIONS: &[&str] = &["4", "6", "8", "10", "12"];
const AUDIO_BITRATES: &[&str] = &["128k", "192k", "256k", "320k", "448k"];
const PHOTO_QUALITIES: &[&str] = &["100", "90", "80", "70", "50"];
const PNG_COMPRESSIONS: &[&str] = &["3", "6", "9"];

/// Категория исходного файла по его расширению.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum FileCategory {
    /// Видеоконтейнеры (`mp4`, `mkv`, `avi`, `mov`, `webm`, `flv`).
    Video,
    /// Аудиофайлы и неизвестные медиаформаты по умолчанию.
    Audio,
    /// Документы (`pdf`, `docx`, `doc`, `txt`, `rtf`).
    Document,
    /// Растровые изображения (`jpg`, `png`, `webp`, `avif`, `heic` и др.).
    Image,
}

const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "flv", "ts", "m2ts", "mts", "m4v", "wmv", "mpg", "mpeg",
    "vob", "3gp", "ogv", "rmvb", "asf",
];
const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "wma", "aiff", "aif", "alac", "ape", "wv",
    "mka", "ac3", "eac3", "dts", "amr", "caf",
];
const DOCUMENT_EXTENSIONS: &[&str] = &[
    "pdf", "docx", "doc", "odt", "rtf", "txt", "xlsx", "xls", "ods", "pptx", "ppt", "odp",
];
const IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "avif", "bmp", "heic", "heif", "gif", "tiff", "tif", "ico", "tga",
];

/// Возвращает категорию файла, соответствующую логике выбора кодировщика.
#[must_use]
pub fn classify_category(file_path: &Path) -> FileCategory {
    let ext = file_path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);

    let Some(ext) = ext.as_deref() else {
        return FileCategory::Audio;
    };

    if VIDEO_EXTENSIONS.contains(&ext) {
        FileCategory::Video
    } else if DOCUMENT_EXTENSIONS.contains(&ext) {
        FileCategory::Document
    } else if IMAGE_EXTENSIONS.contains(&ext) {
        FileCategory::Image
    } else {
        FileCategory::Audio
    }
}

/// Проверяет, относится ли файл по расширению к поддерживаемым медиа- или документ-форматам.
/// Используется при рекурсивном сканировании папок для отсеивания системных и служебных файлов.
#[must_use]
pub fn is_supported_converter_file(file_path: &Path) -> bool {
    let Some(ext) = file_path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return false;
    };

    VIDEO_EXTENSIONS.contains(&ext.as_str())
        || AUDIO_EXTENSIONS.contains(&ext.as_str())
        || DOCUMENT_EXTENSIONS.contains(&ext.as_str())
        || IMAGE_EXTENSIONS.contains(&ext.as_str())
}

/// Форматирует размер файла в байтах в человекочитаемый вид (`0 МБ`, `МБ`, `ГБ`).
#[must_use]
pub fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 МБ".to_string();
    }

    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1024.0 {
        format!("{:.2} ГБ", mb / 1024.0)
    } else {
        format!("{mb:.1} МБ")
    }
}

/// Возвращает элемент списка по индексу с откатом к значению по умолчанию.
#[must_use]
pub fn resolve_choice<'a>(options: &[&'a str], index: i32, fallback: &'a str) -> &'a str {
    usize::try_from(index)
        .ok()
        .and_then(|idx| options.get(idx).copied())
        .unwrap_or(fallback)
}

/// Параметры пакетной конвертации на основе индексов выбранных настроек.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversionOptions {
    /// Целевой каталог сохранения результатов.
    pub target_directory: PathBuf,
    /// Индекс формата видео (`MKV`, `MP4`, `MOV`, `WebM`, `AVI`, `M4V`, `TS`).
    pub video_format_index: i32,
    /// Индекс режима аудио при конвертации видео (`0` — копировать, `1` — перекодировать, `2` — удалить).
    pub video_audio_copy_index: i32,
    /// Индекс формата аудио при перекодировании видео (`AAC`, `OPUS`, `MP3`, `AC3`, `EAC3`, `FLAC`).
    #[serde(default)]
    pub video_audio_format_index: i32,
    /// Индекс режима субтитров при конвертации видео (`0` — копировать, `1` — конвертировать, `2` — удалить).
    #[serde(default)]
    pub video_subtitle_mode_index: i32,
    /// Индекс формата субтитров при конвертации (`SRT`, `ASS`, `WebVTT`, `MOV_TEXT`).
    #[serde(default)]
    pub video_subtitle_format_index: i32,
    /// Индекс формата аудио (`AAC`, `WAV`, `FLAC`, `OPUS`, `MP3`, `ALAC`, `AC3`, `EAC3`).
    pub audio_format_index: i32,
    /// Индекс движка кодирования AAC (`0` — FFmpeg, `1` — QAAC).
    #[serde(default)]
    pub audio_aac_encoder_index: i32,
    /// Индекс качества QAAC (`VBR 109`, `VBR 112`, `VBR 127`).
    pub qaac_quality_index: i32,
    /// Индекс формата документов (`PDF`, `DOCX`, `DOC`).
    pub document_format_index: i32,
    /// Индекс формата изображений (`PNG`, `JPG`, `WEBP`, `AVIF`, `HEIC`, `BMP`, `JPEG`).
    pub photo_format_index: i32,
    /// Индекс качества сжатия фото (`100`, `90`, `80`, `70`, `50`).
    pub photo_quality_index: i32,
    /// Индекс уровня сжатия PNG (`3`, `6`, `9`).
    #[serde(default = "default_png_compression_index")]
    pub png_compression_index: i32,
    /// Индекс битности WAV (`16-bit`, `24-bit`, `32-bit Float`).
    pub wav_bit_depth_index: i32,
    /// Индекс степени сжатия FLAC (`4`, `6`, `8`, `10`, `12`).
    pub flac_compression_index: i32,
    /// Индекс битрейта сжатого аудио (`128k`, `192k`, `256k`, `320k`, `448k`).
    pub bitrate_index: i32,
    /// Использовать ли режим без потерь для WebP.
    pub is_webp_lossless: bool,
    /// Общий флаг перезаписи (устаревший, резервный).
    #[serde(default)]
    pub overwrite_existing: bool,
    /// Перезаписывать ли выходные видеофайлы.
    #[serde(default)]
    pub overwrite_video: bool,
    /// Пользовательский суффикс к имени выходных видеофайлов.
    #[serde(default)]
    pub suffix_video: String,
    /// Перезаписывать ли выходные аудиофайлы.
    #[serde(default)]
    pub overwrite_audio: bool,
    /// Пользовательский суффикс к имени выходных аудиофайлов.
    #[serde(default)]
    pub suffix_audio: String,
    /// Перезаписывать ли выходные документы.
    #[serde(default)]
    pub overwrite_document: bool,
    /// Пользовательский суффикс к имени выходных документов.
    #[serde(default)]
    pub suffix_document: String,
    /// Перезаписывать ли выходные изображения.
    #[serde(default)]
    pub overwrite_image: bool,
    /// Пользовательский суффикс к имени выходных изображений.
    #[serde(default)]
    pub suffix_image: String,
    /// Максимальное число одновременно обрабатываемых видео (`0` — авто).
    #[serde(default)]
    pub concurrency_video: i32,
    /// Максимальное число одновременно обрабатываемых аудио (`0` — авто).
    #[serde(default)]
    pub concurrency_audio: i32,
    /// Максимальное число одновременно обрабатываемых документов (`0` — авто).
    #[serde(default)]
    pub concurrency_document: i32,
    /// Максимальное число одновременно обрабатываемых изображений (`0` — авто).
    #[serde(default)]
    pub concurrency_image: i32,
    /// Сохранять ли результаты в папку исходного файла (если не переопределено выше).
    #[serde(default)]
    pub save_alongside_original: bool,
    /// Индивидуальные папки сохранения по категориям файлов.
    #[serde(default)]
    pub category_target_directories: BTreeMap<FileCategory, PathBuf>,
    /// Индивидуальные папки сохранения по путям отдельных файлов.
    #[serde(default)]
    pub file_target_directories: BTreeMap<String, PathBuf>,
}

const fn default_png_compression_index() -> i32 {
    1
}

fn sanitize_concurrency(value: i32) -> usize {
    usize::try_from(value.clamp(0, 16)).unwrap_or(0)
}

fn resolve_suffix_policy(
    settings: &AppSettings,
    use_suffix: bool,
    custom_suffix: &str,
) -> (bool, String) {
    let (enabled, raw) = if settings.converter_shared_suffix_enabled {
        (settings.use_suffix_shared, settings.suffix_shared.as_str())
    } else {
        (use_suffix, custom_suffix)
    };
    (
        !enabled,
        if enabled {
            raw.to_owned()
        } else {
            String::new()
        },
    )
}

impl ConversionOptions {
    /// Создаёт параметры конвертации на основе текущих пользовательских настроек.
    #[must_use]
    pub fn from_settings(target_directory: impl Into<PathBuf>, settings: &AppSettings) -> Self {
        let (overwrite_video, suffix_video) =
            resolve_suffix_policy(settings, settings.use_suffix_video, &settings.suffix_video);
        let (overwrite_audio, suffix_audio) =
            resolve_suffix_policy(settings, settings.use_suffix_audio, &settings.suffix_audio);
        let (overwrite_document, suffix_document) = resolve_suffix_policy(
            settings,
            settings.use_suffix_document,
            &settings.suffix_document,
        );
        let (overwrite_image, suffix_image) =
            resolve_suffix_policy(settings, settings.use_suffix_image, &settings.suffix_image);

        let resolve_conc = |individual: i32| -> i32 {
            if settings.converter_shared_concurrency_enabled {
                settings.converter_shared_concurrency.clamp(0, 8)
            } else {
                individual.clamp(0, 8)
            }
        };

        Self {
            target_directory: target_directory.into(),
            video_format_index: settings.video_format_index,
            video_audio_copy_index: settings.video_audio_copy_index,
            video_audio_format_index: settings.video_audio_format_index,
            video_subtitle_mode_index: settings.video_subtitle_mode_index,
            video_subtitle_format_index: settings.video_subtitle_format_index,
            audio_format_index: settings.audio_format_index,
            audio_aac_encoder_index: settings.audio_aac_encoder_index,
            qaac_quality_index: settings.qaac_quality_index,
            document_format_index: settings.document_format_index,
            photo_format_index: settings.photo_format_index,
            photo_quality_index: settings.photo_quality_index,
            png_compression_index: settings.png_compression_index,
            wav_bit_depth_index: settings.wav_bit_depth_index,
            flac_compression_index: settings.flac_compression_index,
            bitrate_index: settings.bitrate_index,
            is_webp_lossless: settings.is_webp_lossless,
            overwrite_existing: settings.overwrite_existing,
            overwrite_video,
            suffix_video,
            overwrite_audio,
            suffix_audio,
            overwrite_document,
            suffix_document,
            overwrite_image,
            suffix_image,
            concurrency_video: resolve_conc(settings.converter_concurrency_video),
            concurrency_audio: resolve_conc(settings.converter_concurrency_audio),
            concurrency_document: resolve_conc(settings.converter_concurrency_document),
            concurrency_image: resolve_conc(settings.converter_concurrency_image),
            save_alongside_original: settings.converter_save_alongside_original,
            category_target_directories: BTreeMap::new(),
            file_target_directories: BTreeMap::new(),
        }
    }
}

/// План пакетной конвертации с разбивкой заданий по категориям.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversionPlan {
    /// Задания конвертации видеоконтейнеров.
    pub video_jobs: Vec<ConversionJob>,
    /// Задания кодирования аудио.
    pub audio_jobs: Vec<ConversionJob>,
    /// Задания конвертации изображений.
    pub image_jobs: Vec<ConversionJob>,
    /// Задания конвертации документов.
    pub document_jobs: Vec<ConversionJob>,
    /// Пути к отсутствующим на диске исходным файлам.
    pub missing_files: Vec<PathBuf>,
    /// Выбранный формат видео.
    pub selected_video_format: String,
    /// Выбранный формат аудио.
    pub selected_audio_format: String,
    /// Выбранный формат документов.
    pub selected_document_format: String,
    /// Выбранный формат изображений.
    pub selected_photo_format: String,
    /// Выбранное качество QAAC.
    pub qaac_quality: String,
    /// Выбранная битность WAV.
    pub wav_bit_depth: String,
    /// Выбранная степень сжатия FLAC.
    pub flac_compression: String,
    /// Выбранный битрейт аудио.
    pub bitrate: String,
    /// Выбранное качество изображений.
    pub photo_quality: String,
    /// Максимальное число одновременно обрабатываемых видео (`0` — авто).
    #[serde(default)]
    pub max_concurrent_video: usize,
    /// Максимальное число одновременно обрабатываемых аудио (`0` — авто).
    #[serde(default)]
    pub max_concurrent_audio: usize,
    /// Максимальное число одновременно обрабатываемых документов (`0` — авто).
    #[serde(default)]
    pub max_concurrent_document: usize,
    /// Максимальное число одновременно обрабатываемых изображений (`0` — авто).
    #[serde(default)]
    pub max_concurrent_image: usize,
}

impl ConversionPlan {
    /// Возвращает суммарное количество заданий во всех категориях.
    #[must_use]
    pub fn total_jobs(&self) -> usize {
        self.video_jobs.len()
            + self.audio_jobs.len()
            + self.image_jobs.len()
            + self.document_jobs.len()
    }
}

/// Строит план пакетной конвертации по списку входных файлов и настройкам.
#[must_use]
pub fn build_conversion_plan(files: &[PathBuf], options: &ConversionOptions) -> ConversionPlan {
    let mut plan = ConversionPlan {
        video_jobs: Vec::new(),
        audio_jobs: Vec::new(),
        image_jobs: Vec::new(),
        document_jobs: Vec::new(),
        missing_files: Vec::new(),
        selected_video_format: resolve_choice(VIDEO_FORMATS, options.video_format_index, "MKV")
            .to_string(),
        selected_audio_format: resolve_choice(AUDIO_FORMATS, options.audio_format_index, "AAC")
            .to_string(),
        selected_document_format: resolve_choice(
            DOCUMENT_FORMATS,
            options.document_format_index,
            "PDF",
        )
        .to_string(),
        selected_photo_format: resolve_choice(PHOTO_FORMATS, options.photo_format_index, "PNG")
            .to_string(),
        qaac_quality: resolve_choice(QAAC_QUALITIES, options.qaac_quality_index, "VBR 127")
            .to_string(),
        wav_bit_depth: resolve_choice(WAV_BIT_DEPTHS, options.wav_bit_depth_index, "24-bit")
            .to_string(),
        flac_compression: resolve_choice(FLAC_COMPRESSIONS, options.flac_compression_index, "8")
            .to_string(),
        bitrate: resolve_choice(AUDIO_BITRATES, options.bitrate_index, "256k").to_string(),
        photo_quality: resolve_choice(PHOTO_QUALITIES, options.photo_quality_index, "90")
            .to_string(),
        max_concurrent_video: sanitize_concurrency(options.concurrency_video),
        max_concurrent_audio: sanitize_concurrency(options.concurrency_audio),
        max_concurrent_document: sanitize_concurrency(options.concurrency_document),
        max_concurrent_image: sanitize_concurrency(options.concurrency_image),
    };

    let video_audio_mode = match options.video_audio_copy_index {
        0 => "copy",
        1 => "transcode",
        _ => "none",
    };
    let video_audio_format =
        resolve_choice(VIDEO_AUDIO_FORMATS, options.video_audio_format_index, "AAC");
    let video_subtitle_mode = match options.video_subtitle_mode_index {
        0 => "copy",
        1 => "convert",
        _ => "none",
    };
    let video_subtitle_format = resolve_choice(
        VIDEO_SUBTITLE_FORMATS,
        options.video_subtitle_format_index,
        "SRT",
    );
    let aac_encoder = if options.audio_aac_encoder_index == 1 {
        "qaac"
    } else {
        "ffmpeg"
    };
    let png_compression = resolve_choice(PNG_COMPRESSIONS, options.png_compression_index, "6");

    let mut normalized_file_targets = BTreeMap::new();
    for (raw_key, target_dir) in &options.file_target_directories {
        if has_non_empty_path(target_dir) {
            normalized_file_targets.insert(normalize_file_key(raw_key), target_dir.clone());
        }
    }

    let job_ctx = PlanJobContext {
        target_directory: &options.target_directory,
        save_alongside_original: options.save_alongside_original,
        category_target_directories: &options.category_target_directories,
        raw_file_target_directories: &options.file_target_directories,
        normalized_file_targets: &normalized_file_targets,
        video_audio_mode,
        video_audio_format,
        video_subtitle_mode,
        video_subtitle_format,
        aac_encoder,
        png_compression,
        is_webp_lossless: options.is_webp_lossless,
        overwrite_video: options.overwrite_video || options.overwrite_existing,
        suffix_video: &options.suffix_video,
        overwrite_audio: options.overwrite_audio || options.overwrite_existing,
        suffix_audio: &options.suffix_audio,
        overwrite_document: options.overwrite_document || options.overwrite_existing,
        suffix_document: &options.suffix_document,
        overwrite_image: options.overwrite_image || options.overwrite_existing,
        suffix_image: &options.suffix_image,
    };

    for file_path in files {
        if !file_path.exists() {
            plan.missing_files.push(file_path.clone());
            continue;
        }

        append_job_for_file(&mut plan, file_path, &job_ctx);
    }

    plan
}

fn has_non_empty_path(path: &Path) -> bool {
    path.to_str()
        .map(str::trim)
        .map_or(!path.as_os_str().is_empty(), |s| !s.is_empty())
}

fn normalize_file_key(raw: &str) -> String {
    let trimmed = raw.trim();
    #[cfg(windows)]
    {
        trimmed.replace('/', "\\").to_ascii_lowercase()
    }
    #[cfg(target_os = "macos")]
    {
        trimmed.replace('\\', "/").to_ascii_lowercase()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        trimmed.replace('\\', "/")
    }
}

fn resolve_file_output_directory(
    file_path: &Path,
    category: FileCategory,
    ctx: &PlanJobContext<'_>,
) -> PathBuf {
    let raw_key = file_path.to_string_lossy();
    if let Some(dir) = ctx
        .raw_file_target_directories
        .get(raw_key.as_ref())
        .filter(|d| has_non_empty_path(d))
    {
        return dir.clone();
    }

    let norm_key = normalize_file_key(&raw_key);
    if let Some(dir) = ctx
        .normalized_file_targets
        .get(&norm_key)
        .filter(|d| has_non_empty_path(d))
    {
        return dir.clone();
    }

    if let Some(dir) = ctx
        .category_target_directories
        .get(&category)
        .filter(|d| has_non_empty_path(d))
    {
        return dir.clone();
    }

    if ctx.save_alongside_original
        && let Some(parent) = file_path.parent().filter(|p| !p.as_os_str().is_empty())
    {
        return parent.to_path_buf();
    }

    ctx.target_directory.to_path_buf()
}

struct PlanJobContext<'a> {
    target_directory: &'a Path,
    save_alongside_original: bool,
    category_target_directories: &'a BTreeMap<FileCategory, PathBuf>,
    raw_file_target_directories: &'a BTreeMap<String, PathBuf>,
    normalized_file_targets: &'a BTreeMap<String, PathBuf>,
    video_audio_mode: &'a str,
    video_audio_format: &'a str,
    video_subtitle_mode: &'a str,
    video_subtitle_format: &'a str,
    aac_encoder: &'a str,
    png_compression: &'a str,
    is_webp_lossless: bool,
    overwrite_video: bool,
    suffix_video: &'a str,
    overwrite_audio: bool,
    suffix_audio: &'a str,
    overwrite_document: bool,
    suffix_document: &'a str,
    overwrite_image: bool,
    suffix_image: &'a str,
}

fn append_job_for_file(plan: &mut ConversionPlan, file_path: &Path, ctx: &PlanJobContext<'_>) {
    let mut settings = BTreeMap::new();
    let category = classify_category(file_path);
    let output_dir = resolve_file_output_directory(file_path, category, ctx);

    match category {
        FileCategory::Video => {
            settings.insert(
                "overwriteExisting".to_string(),
                ctx.overwrite_video.to_string(),
            );
            if !ctx.suffix_video.trim().is_empty() {
                settings.insert(
                    "outputSuffix".to_string(),
                    ctx.suffix_video.trim().to_string(),
                );
            }
            settings.insert("audioMode".to_string(), ctx.video_audio_mode.to_string());
            settings.insert(
                "videoAudioFormat".to_string(),
                ctx.video_audio_format.to_string(),
            );
            settings.insert(
                "copyAudio".to_string(),
                (ctx.video_audio_mode == "copy").to_string(),
            );
            settings.insert(
                "subtitleMode".to_string(),
                ctx.video_subtitle_mode.to_string(),
            );
            settings.insert(
                "subtitleFormat".to_string(),
                ctx.video_subtitle_format.to_string(),
            );
            plan.video_jobs.push(ConversionJob::create(
                file_path,
                output_dir,
                &plan.selected_video_format,
                Some(settings),
            ));
        }
        FileCategory::Document => {
            settings.insert(
                "overwriteExisting".to_string(),
                ctx.overwrite_document.to_string(),
            );
            if !ctx.suffix_document.trim().is_empty() {
                settings.insert(
                    "outputSuffix".to_string(),
                    ctx.suffix_document.trim().to_string(),
                );
            }
            plan.document_jobs.push(ConversionJob::create(
                file_path,
                output_dir,
                &plan.selected_document_format,
                Some(settings),
            ));
        }
        FileCategory::Image => {
            settings.insert(
                "overwriteExisting".to_string(),
                ctx.overwrite_image.to_string(),
            );
            if !ctx.suffix_image.trim().is_empty() {
                settings.insert(
                    "outputSuffix".to_string(),
                    ctx.suffix_image.trim().to_string(),
                );
            }
            settings.insert("PhotoQuality".to_string(), plan.photo_quality.clone());
            settings.insert(
                "PngCompression".to_string(),
                ctx.png_compression.to_string(),
            );
            settings.insert(
                "IsWebpLossless".to_string(),
                ctx.is_webp_lossless.to_string(),
            );
            plan.image_jobs.push(ConversionJob::create(
                file_path,
                output_dir,
                &plan.selected_photo_format,
                Some(settings),
            ));
        }
        FileCategory::Audio => {
            settings.insert(
                "overwriteExisting".to_string(),
                ctx.overwrite_audio.to_string(),
            );
            if !ctx.suffix_audio.trim().is_empty() {
                settings.insert(
                    "outputSuffix".to_string(),
                    ctx.suffix_audio.trim().to_string(),
                );
            }
            let quality =
                if plan.selected_audio_format == "AAC" || plan.selected_audio_format == "QAAC" {
                    plan.qaac_quality.clone()
                } else {
                    "VBR 127".to_string()
                };
            settings.insert("aacEncoder".to_string(), ctx.aac_encoder.to_string());
            settings.insert("quality".to_string(), quality);
            settings.insert("bitrate".to_string(), plan.bitrate.clone());
            settings.insert("bitDepth".to_string(), plan.wav_bit_depth.clone());
            settings.insert("compression".to_string(), plan.flac_compression.clone());
            plan.audio_jobs.push(ConversionJob::create(
                file_path,
                output_dir,
                &plan.selected_audio_format,
                Some(settings),
            ));
        }
    }
}
