//! Хранилище пользовательских настроек `settings.json` с миграцией схемы v0→v3,
//! санитизацией границ, резервным копированием повреждённых файлов и атомарной записью.

use crate::write_atomic;
use crate::{AppPaths, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tracing::warn;

/// Имя файла настроек в каталоге данных.
const SETTINGS_FILE_NAME: &str = "settings.json";

/// Текущая версия схемы настроек (полностью совместима с C# `SettingsService`).
pub const CURRENT_SCHEMA_VERSION: i32 = 3;

/// Название приложения по умолчанию.
pub const DEFAULT_APP_NAME: &str = "Melcora";

/// Набор пользовательских настроек приложения.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    /// Версия схемы для миграции.
    pub schema_version: i32,
    /// Название программы, выводимое в заголовке окна и на главной странице.
    pub app_name: String,

    /// Индекс темы: `0` — светлая, `1` — тёмная, `2` — системная.
    pub selected_theme_index: i32,
    /// Индекс эффекта фона окна:
    /// Windows (`2` — Acrylic, `4` — Glass Blur, `3` — без эффекта),
    /// macOS (`0` — Подложка, `1` — Sidebar, `2` — Матовое стекло, `4` — Popover, `5` — FullScreenUI, `6` — Liquid Glass, `3` — без эффекта),
    /// Linux (`2` — прозрачный буфер, `3` — сплошной фон).
    pub selected_backdrop_index: i32,
    /// Интенсивность тонирования фона (`10..=95`, по умолчанию `50`).
    pub backdrop_intensity: i32,
    /// Декоративная атмосфера фона (`0` — нет, `1` — Аврора, `2` — зерно, `3` — Аврора + зерно).
    pub backdrop_atmosphere: i32,
    /// Имя файла портативного фонового изображения в каталоге данных (`backdrop.jpg` и т.п.).
    pub backdrop_image_path: String,
    /// Радиус размытия пользовательского фонового изображения в пикселях (`0..=64`, по умолчанию `18`).
    pub backdrop_image_blur: i32,
    /// Видимость (непрозрачность) пользовательского фонового изображения (`5..=100%`, по умолчанию `35`).
    pub backdrop_image_opacity: i32,

    /// Индекс целевого формата видео в Конвертере.
    pub video_format_index: i32,
    /// Индекс режима аудио при конвертации видео (`0` — копировать, `1` — перекодировать, `2` — удалить).
    pub video_audio_copy_index: i32,
    /// Индекс целевого формата аудио при перекодировании видео (`AAC`, `OPUS`, `MP3`, `AC3`, `EAC3`, `FLAC`).
    pub video_audio_format_index: i32,
    /// Индекс режима субтитров при конвертации видео (`0` — копировать, `1` — конвертировать, `2` — удалить).
    pub video_subtitle_mode_index: i32,
    /// Индекс целевого формата субтитров (`SRT`, `ASS`, `WebVTT`, `MOV_TEXT`).
    pub video_subtitle_format_index: i32,
    /// Индекс целевого формата аудио в Конвертере.
    pub audio_format_index: i32,
    /// Индекс кодировщика для формата AAC (`0` — FFmpeg, `1` — QAAC).
    pub audio_aac_encoder_index: i32,
    /// Индекс качества QAAC.
    pub qaac_quality_index: i32,
    /// Индекс целевого формата документов.
    pub document_format_index: i32,
    /// Индекс целевого формата изображений (`0` — PNG по умолчанию).
    pub photo_format_index: i32,
    /// Индекс качества сжатия фото (`100`, `90`, `80`, `70`, `50`).
    pub photo_quality_index: i32,
    /// Индекс уровня сжатия PNG (`0` — быстрое 3, `1` — стандарт 6, `2` — максимум 9).
    pub png_compression_index: i32,
    /// Индекс разрядности WAV (`0` — 16-bit, `1` — 24-bit, `2` — 32-bit Float).
    pub wav_bit_depth_index: i32,
    /// Индекс уровня сжатия FLAC (`0`..=`4`).
    pub flac_compression_index: i32,
    /// Индекс битрейта аудио (`0` — 128k, `1` — 192k, `2` — 256k, `3` — 320k, `4` — 448k).
    pub bitrate_index: i32,
    /// Режим сжатия WebP без потерь.
    pub is_webp_lossless: bool,
    /// Общий флаг перезаписи (устаревший, сохранён для совместимости).
    pub overwrite_existing: bool,
    /// Включена ли приписка к имени выходных видеофайлов (по умолчанию выключена).
    pub use_suffix_video: bool,
    /// Перезаписывать ли выходные видеофайлы (для совместимости).
    pub overwrite_video: bool,
    /// Пользовательский суффикс к имени выходных видеофайлов.
    pub suffix_video: String,
    /// Включена ли приписка к имени выходных аудиофайлов (по умолчанию выключена).
    pub use_suffix_audio: bool,
    /// Перезаписывать ли выходные аудиофайлы (для совместимости).
    pub overwrite_audio: bool,
    /// Пользовательский суффикс к имени выходных аудиофайлов.
    pub suffix_audio: String,
    /// Включена ли приписка к имени выходных документов (по умолчанию выключена).
    pub use_suffix_document: bool,
    /// Перезаписывать ли выходные документы (для совместимости).
    pub overwrite_document: bool,
    /// Пользовательский суффикс к имени выходных документов.
    pub suffix_document: String,
    /// Включена ли приписка к имени выходных изображений (по умолчанию выключена).
    pub use_suffix_image: bool,
    /// Перезаписывать ли выходные изображения (для совместимости).
    pub overwrite_image: bool,
    /// Пользовательский суффикс к имени выходных изображений.
    pub suffix_image: String,
    /// Активная вкладка категории в Конвертере (`0..=4`, где `4` — общие настройки).
    pub converter_active_category: i32,
    /// Активная левая вкладка в Конвертере (`"files"` или `"logs"`).
    pub converter_left_pane: String,
    /// Последняя папка сохранения в Конвертере.
    pub converter_target_directory: String,
    /// Сохранять ли сконвертированные файлы в папку соответствующего оригинала.
    pub converter_save_alongside_original: bool,
    /// Включена ли общая настройка одновременной обработки для всех категорий.
    pub converter_shared_concurrency_enabled: bool,
    /// Общее число одновременно обрабатываемых файлов (`0` — Авто, `1..=8`).
    pub converter_shared_concurrency: i32,
    /// Число одновременно обрабатываемых видеофайлов (`0` — Авто, `1..=8`).
    pub converter_concurrency_video: i32,
    /// Число одновременно обрабатываемых аудиофайлов (`0` — Авто, `1..=8`).
    pub converter_concurrency_audio: i32,
    /// Число одновременно обрабатываемых документов (`0` — Авто, `1..=8`).
    pub converter_concurrency_document: i32,
    /// Число одновременно обрабатываемых изображений (`0` — Авто, `1..=8`).
    pub converter_concurrency_image: i32,
    /// Включена ли общая настройка приписки к имени для всех категорий.
    pub converter_shared_suffix_enabled: bool,
    /// Включена ли общая приписка к имени выходных файлов.
    pub use_suffix_shared: bool,
    /// Общий суффикс к имени выходных файлов.
    pub suffix_shared: String,

    /// Режим загрузки (`0` — видео+аудио, `1` — аудио, `2` — видео+субтитры).
    pub download_type_index: i32,
    /// Индекс качества загрузки видео.
    pub download_quality_index: i32,
    /// Индекс формата аудио в Загрузчике.
    pub download_audio_format_index: i32,
    /// Использовать ли cookies браузера.
    pub use_browser_cookies: bool,
    /// Индекс выбранного браузера для cookies.
    pub selected_browser_index: i32,
    /// Встраивать ли метаданные и обложку в загруженный файл.
    pub embed_metadata: bool,
    /// Включена ли авторизация пресетом.
    pub is_auth_enabled: bool,
    /// Упаковывать ли загруженные субтитры в MKV.
    pub downloader_pack_subs_into_mkv: bool,
    /// Активная вкладка инфо-блока в Загрузчике (`"info"` или `"logs"`).
    pub downloader_info_tab: String,
    /// Последняя папка сохранения в Загрузчике.
    pub downloader_output_directory: String,

    /// Извлекать ли видеопотоки в Экстракторе.
    pub extract_video: bool,
    /// Извлекать ли аудиодорожки в Экстракторе.
    pub extract_audio: bool,
    /// Извлекать ли субтитры в Экстракторе.
    pub extract_subtitles: bool,
    /// Извлекать ли шрифты/вложения в Экстракторе.
    pub extract_fonts: bool,
    /// Упаковывать ли извлечённые потоки в контейнеры.
    pub pack_to_containers: bool,
    /// Создавать ли подпапку для извлечённых файлов.
    pub create_subfolder: bool,
    /// Активная левая вкладка в Экстракторе (`"files"`, `"tree"` или `"logs"`).
    pub extractor_left_pane: String,
    /// Последняя папка сохранения в Экстракторе.
    pub extractor_output_directory: String,
    /// Сохранять ли извлечённые потоки в папку соответствующего оригинала.
    pub extractor_save_alongside_original: bool,

    /// Сохранённая ширина окна.
    pub window_width: i32,
    /// Сохранённая высота окна.
    pub window_height: i32,
    /// Сохранённая координата X окна (`-1` — не задана).
    pub window_x: i32,
    /// Сохранённая координата Y окна (`-1` — не задана).
    pub window_y: i32,
    /// Сохранять ли размеры и положение главного окна между запусками.
    pub remember_window_size: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: 0,
            app_name: DEFAULT_APP_NAME.to_owned(),
            selected_theme_index: 2,
            selected_backdrop_index: 2,
            backdrop_intensity: 50,
            backdrop_atmosphere: 0,
            backdrop_image_path: String::new(),
            backdrop_image_blur: 18,
            backdrop_image_opacity: 35,
            video_format_index: 0,
            video_audio_copy_index: 0,
            video_audio_format_index: 0,
            video_subtitle_mode_index: 0,
            video_subtitle_format_index: 0,
            audio_format_index: 0,
            audio_aac_encoder_index: if cfg!(target_os = "windows") { 1 } else { 0 },
            qaac_quality_index: 2,
            document_format_index: 0,
            photo_format_index: 0,
            photo_quality_index: 1,
            png_compression_index: 1,
            wav_bit_depth_index: 1,
            flac_compression_index: 2,
            bitrate_index: 2,
            is_webp_lossless: false,
            overwrite_existing: false,
            use_suffix_video: false,
            overwrite_video: true,
            suffix_video: "_conv".to_owned(),
            use_suffix_audio: false,
            overwrite_audio: true,
            suffix_audio: "_conv".to_owned(),
            use_suffix_document: false,
            overwrite_document: true,
            suffix_document: "_conv".to_owned(),
            use_suffix_image: false,
            overwrite_image: true,
            suffix_image: "_conv".to_owned(),
            converter_active_category: 0,
            converter_left_pane: "files".to_owned(),
            converter_target_directory: String::new(),
            converter_save_alongside_original: false,
            converter_shared_concurrency_enabled: false,
            converter_shared_concurrency: 0,
            converter_concurrency_video: 0,
            converter_concurrency_audio: 0,
            converter_concurrency_document: 0,
            converter_concurrency_image: 0,
            converter_shared_suffix_enabled: false,
            use_suffix_shared: false,
            suffix_shared: "_conv".to_owned(),
            download_type_index: 0,
            download_quality_index: 0,
            download_audio_format_index: 0,
            use_browser_cookies: false,
            selected_browser_index: 0,
            embed_metadata: true,
            is_auth_enabled: false,
            downloader_pack_subs_into_mkv: true,
            downloader_info_tab: "info".to_owned(),
            downloader_output_directory: String::new(),
            extract_video: true,
            extract_audio: true,
            extract_subtitles: true,
            extract_fonts: true,
            pack_to_containers: false,
            create_subfolder: true,
            extractor_left_pane: "tree".to_owned(),
            extractor_output_directory: String::new(),
            extractor_save_alongside_original: false,
            window_width: 0,
            window_height: 0,
            window_x: -1,
            window_y: -1,
            remember_window_size: false,
        }
    }
}

impl AppSettings {
    /// Нормализует название программы, подставляя [`DEFAULT_APP_NAME`] при пустом вводе.
    pub fn set_app_name(&mut self, value: &str) {
        let trimmed = value.trim();
        self.app_name = if trimmed.is_empty() {
            DEFAULT_APP_NAME.to_owned()
        } else {
            trimmed.to_owned()
        };
    }

    /// Выполняет последовательную миграцию схемы с версий 0/1/2 до [`CURRENT_SCHEMA_VERSION`]
    /// и ограничивает индексы темы/фона допустимыми диапазонами.
    pub fn migrate_and_sanitize(&mut self) {
        if self.schema_version < 1 {
            self.schema_version = 1;
        }
        if self.schema_version < 2 {
            self.schema_version = 2;
        }
        if self.schema_version < 3 {
            let prev = self.app_name.trim();
            if prev.eq_ignore_ascii_case("Anvil")
                || prev.eq_ignore_ascii_case("Leo IncForge")
                || prev.eq_ignore_ascii_case("Leo_IncForge")
                || prev.eq_ignore_ascii_case("Leo.IncForge")
            {
                self.app_name = DEFAULT_APP_NAME.to_owned();
            }
            self.schema_version = 3;
        }

        let trimmed_name = self.app_name.trim();
        if trimmed_name.is_empty() {
            self.app_name = DEFAULT_APP_NAME.to_owned();
        } else if trimmed_name.len() != self.app_name.len() {
            self.app_name = trimmed_name.to_owned();
        }

        self.selected_theme_index = self.selected_theme_index.clamp(0, 2);
        self.selected_backdrop_index = self.selected_backdrop_index.clamp(0, 6);
        self.backdrop_intensity = if self.backdrop_intensity <= 0 {
            50
        } else {
            self.backdrop_intensity.clamp(10, 95)
        };
        self.backdrop_atmosphere = self.backdrop_atmosphere.clamp(0, 3);
        self.backdrop_image_blur = self.backdrop_image_blur.clamp(0, 64);
        self.backdrop_image_opacity = if self.backdrop_image_opacity <= 0 {
            35
        } else {
            self.backdrop_image_opacity.clamp(5, 100)
        };
        self.video_format_index = self.video_format_index.clamp(0, 6);
        self.video_audio_copy_index = self.video_audio_copy_index.clamp(0, 2);
        self.video_audio_format_index = self.video_audio_format_index.clamp(0, 5);
        self.video_subtitle_mode_index = self.video_subtitle_mode_index.clamp(0, 2);
        self.video_subtitle_format_index = self.video_subtitle_format_index.clamp(0, 3);
        self.audio_format_index = self.audio_format_index.clamp(0, 7);
        self.audio_aac_encoder_index = self.audio_aac_encoder_index.clamp(0, 1);
        self.qaac_quality_index = self.qaac_quality_index.clamp(0, 2);
        self.document_format_index = self.document_format_index.clamp(0, 2);
        self.photo_format_index = self.photo_format_index.clamp(0, 6);
        self.photo_quality_index = self.photo_quality_index.clamp(0, 4);
        self.png_compression_index = self.png_compression_index.clamp(0, 2);
        self.wav_bit_depth_index = self.wav_bit_depth_index.clamp(0, 2);
        self.flac_compression_index = self.flac_compression_index.clamp(0, 4);
        self.bitrate_index = self.bitrate_index.clamp(0, 4);
        self.converter_active_category = self.converter_active_category.clamp(0, 4);
        self.converter_shared_concurrency = self.converter_shared_concurrency.clamp(0, 8);
        self.converter_concurrency_video = self.converter_concurrency_video.clamp(0, 8);
        self.converter_concurrency_audio = self.converter_concurrency_audio.clamp(0, 8);
        self.converter_concurrency_document = self.converter_concurrency_document.clamp(0, 8);
        self.converter_concurrency_image = self.converter_concurrency_image.clamp(0, 8);
        if self.converter_left_pane != "files" && self.converter_left_pane != "logs" {
            self.converter_left_pane = "files".to_owned();
        }
        if self.downloader_info_tab != "info" && self.downloader_info_tab != "logs" {
            self.downloader_info_tab = "info".to_owned();
        }
        if self.extractor_left_pane != "files"
            && self.extractor_left_pane != "tree"
            && self.extractor_left_pane != "logs"
        {
            self.extractor_left_pane = "tree".to_owned();
        }
        self.selected_browser_index = self.selected_browser_index.clamp(0, 6);
    }
}

/// Потокобезопасный менеджер чтения и сохранения настроек приложения.
pub struct SettingsStore {
    file_path: PathBuf,
    temp_dir: PathBuf,
    state: Mutex<AppSettings>,
    persistence: Mutex<()>,
}

impl std::fmt::Debug for SettingsStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsStore")
            .field("file_path", &self.file_path)
            .finish_non_exhaustive()
    }
}

impl SettingsStore {
    /// Создаёт хранилище настроек и сразу загружает/мигрирует `settings.json`.
    #[must_use]
    pub fn load(app_paths: &Arc<dyn AppPaths>) -> Self {
        let file_path = app_paths.data_directory().join(SETTINGS_FILE_NAME);
        let temp_dir = app_paths.temp_directory().to_path_buf();
        let initial = load_from_disk(&file_path);

        Self {
            file_path,
            temp_dir,
            state: Mutex::new(initial),
            persistence: Mutex::new(()),
        }
    }

    /// Возвращает путь к каталогу временных файлов.
    #[must_use]
    pub fn temp_directory(&self) -> &Path {
        &self.temp_dir
    }

    /// Возвращает актуальный снимок настроек.
    #[must_use]
    pub fn snapshot(&self) -> AppSettings {
        self.state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Обновляет настройки в памяти без немедленной записи на диск (для частых событий окна).
    pub fn update_in_memory<F>(&self, mutator: F)
    where
        F: FnOnce(&mut AppSettings),
    {
        let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
        mutator(&mut guard);
        guard.migrate_and_sanitize();
    }

    /// Атомарно применяет обновление к настройкам, санитизирует значения и сохраняет на диск.
    pub fn update<F>(&self, mutator: F) -> Result<AppSettings>
    where
        F: FnOnce(&mut AppSettings),
    {
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            mutator(&mut guard);
            guard.migrate_and_sanitize();
            guard.clone()
        };

        self.save_snapshot(&snapshot)?;
        Ok(snapshot)
    }

    /// Объединяет изменения клиента с актуальным состоянием, отклоняя конфликты полей.
    pub fn merge_snapshot(
        &self,
        base: &AppSettings,
        incoming: &AppSettings,
    ) -> Result<AppSettings> {
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let mut current = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let encode = |settings: &AppSettings| {
            serde_json::to_value(settings)
                .map_err(|err| crate::MelcoraError::InvalidInput(err.to_string()))
        };
        let base_value = encode(base)?;
        let incoming_value = encode(incoming)?;
        let mut merged = encode(&current)?;
        if let (Some(base), Some(incoming), Some(target)) = (
            base_value.as_object(),
            incoming_value.as_object(),
            merged.as_object_mut(),
        ) {
            for (key, value) in incoming {
                if base.get(key) == Some(value) {
                    continue;
                }
                if target.get(key) != base.get(key) && target.get(key) != Some(value) {
                    return Err(crate::MelcoraError::InvalidInput(format!(
                        "Настройка {key} изменена в другом окне; обновите экран"
                    )));
                }
                target.insert(key.clone(), value.clone());
            }
        }
        let mut updated: AppSettings = serde_json::from_value(merged)
            .map_err(|err| crate::MelcoraError::InvalidInput(err.to_string()))?;
        updated.migrate_and_sanitize();
        self.save_snapshot(&updated)?;
        *current = updated.clone();
        Ok(updated)
    }

    /// Сохраняет текущие настройки в `settings.json` атомарным переименованием.
    pub fn save(&self) -> Result<()> {
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = self.snapshot();
        self.save_snapshot(&snapshot)
    }

    fn save_snapshot(&self, snapshot: &AppSettings) -> Result<()> {
        let mut normalized = snapshot.clone();
        normalized.migrate_and_sanitize();
        let json = serde_json::to_string_pretty(&normalized).map_err(|err| {
            crate::MelcoraError::ParseError {
                context: "settings.json".to_owned(),
                message: err.to_string(),
            }
        })?;
        write_atomic(&self.file_path, json.as_bytes())
    }
}

fn load_from_disk(file_path: &Path) -> AppSettings {
    if !file_path.is_file() {
        let mut defaults = AppSettings::default();
        defaults.migrate_and_sanitize();
        return defaults;
    }

    let content = match fs::read_to_string(file_path) {
        Ok(txt) => txt,
        Err(err) => {
            warn!(error = %err, path = %file_path.display(), "Не удалось прочитать файл настроек");
            let mut defaults = AppSettings::default();
            defaults.migrate_and_sanitize();
            return defaults;
        }
    };

    match serde_json::from_str::<AppSettings>(&content) {
        Ok(mut loaded) => {
            let version_before = loaded.schema_version;
            loaded.migrate_and_sanitize();
            if version_before < CURRENT_SCHEMA_VERSION
                && let Ok(json) = serde_json::to_string_pretty(&loaded)
            {
                let _ = write_atomic(file_path, json.as_bytes());
            }
            loaded
        }
        Err(err) => {
            warn!(
                error = %err,
                path = %file_path.display(),
                "Файл настроек повреждён; создаётся резервная копия и применяются значения по умолчанию"
            );
            backup_corrupted_file(file_path);
            let mut defaults = AppSettings::default();
            defaults.migrate_and_sanitize();
            defaults
        }
    }
}

fn backup_corrupted_file(file_path: &Path) {
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let Some(name) = file_path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let backup = file_path.with_file_name(format!("{name}.broken-{stamp}"));
    if let Err(err) = fs::rename(file_path, backup) {
        warn!(error = %err, "Резервная копия повреждённого файла настроек не создана");
    }
}
