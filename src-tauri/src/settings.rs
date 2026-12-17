//! User settings storage (`settings.json`) with v0->v3 schema migration,
//! range sanitization, corrupted file backup, and atomic writes.

use crate::background_remover::BackgroundRemoverOptions;
use crate::photo_master::PhotoMasterOptions;
use crate::transcoder::TranscodeOptions;
use crate::write_atomic;
use crate::{AppPaths, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tracing::warn;

struct VersionedSettings {
    settings: AppSettings,
    revision: u64,
}

/// Settings file name inside the data directory.
const SETTINGS_FILE_NAME: &str = "settings.json";

/// Current settings schema version (fully compatible with the C# `SettingsService`).
pub const CURRENT_SCHEMA_VERSION: i32 = 3;

/// Default application name.
pub const DEFAULT_APP_NAME: &str = "Melcora";
/// Default UI language (`"ru"`).
pub const DEFAULT_LANGUAGE: &str = "ru";

fn default_language() -> String {
    DEFAULT_LANGUAGE.to_owned()
}

/// Application user settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    /// Schema version for migrations.
    pub schema_version: i32,
    /// Application name displayed in window title and home screen.
    pub app_name: String,
    /// Interface language (`"ru"` or `"en"`).
    #[serde(default = "default_language")]
    pub language: String,

    /// Theme index: `0` = Light, `1` = Dark, `2` = System.
    pub selected_theme_index: i32,
    /// Window backdrop effect index:
    /// Windows (`2` = Acrylic, `4` = Glass Blur, `3` = None),
    /// macOS (`0` = UnderWindowBackground, `1` = Sidebar, `2` = HudWindow, `4` = Popover, `5` = FullScreenUI, `6` = Liquid Glass, `3` = None),
    /// Linux (`2` = transparent buffer, `3` = solid background).
    pub selected_backdrop_index: i32,
    /// Backdrop tint intensity (`10..=95`, default `50`).
    pub backdrop_intensity: i32,
    /// Decorative background atmosphere (`0` = none, `1` = Aurora, `2` = grain, `3` = Aurora + grain).
    pub backdrop_atmosphere: i32,
    /// Portable backdrop image file name in the data directory (`backdrop.jpg`, etc.).
    pub backdrop_image_path: String,
    /// Custom backdrop image blur radius in pixels (`0..=64`, default `18`).
    pub backdrop_image_blur: i32,
    /// Custom backdrop image opacity (`5..=100%`, default `35`).
    pub backdrop_image_opacity: i32,

    /// Target video format index in Converter.
    pub video_format_index: i32,
    /// Video audio handling mode index (`0` = copy, `1` = re-encode, `2` = remove).
    pub video_audio_copy_index: i32,
    /// Target audio format index when re-encoding video (`AAC`, `OPUS`, `MP3`, `AC3`, `EAC3`, `FLAC`).
    pub video_audio_format_index: i32,
    /// Video subtitle handling mode index (`0` = copy, `1` = convert, `2` = remove).
    pub video_subtitle_mode_index: i32,
    /// Target subtitle format index (`SRT`, `ASS`, `WebVTT`, `MOV_TEXT`).
    pub video_subtitle_format_index: i32,
    /// Target audio format index in Converter.
    pub audio_format_index: i32,
    /// AAC encoder index (`0` = FFmpeg, `1` = QAAC).
    pub audio_aac_encoder_index: i32,
    /// QAAC quality index.
    pub qaac_quality_index: i32,
    /// Target document format index.
    pub document_format_index: i32,
    /// Target image format index (`0` = PNG by default).
    pub photo_format_index: i32,
    /// Photo compression quality index (`100`, `90`, `80`, `70`, `50`).
    pub photo_quality_index: i32,
    /// PNG compression level index (`0` = fast 3, `1` = standard 6, `2` = maximum 9).
    pub png_compression_index: i32,
    /// WAV bit depth index (`0` = 16-bit, `1` = 24-bit, `2` = 32-bit Float).
    pub wav_bit_depth_index: i32,
    /// FLAC compression level index (`0`..=`4`).
    pub flac_compression_index: i32,
    /// Audio bitrate index (`0` = 128k, `1` = 192k, `2` = 256k, `3` = 320k, `4` = 448k).
    pub bitrate_index: i32,
    /// Lossless WebP compression mode.
    pub is_webp_lossless: bool,
    /// Global overwrite flag (legacy, kept for compatibility).
    pub overwrite_existing: bool,
    /// Whether output video filenames use a suffix (disabled by default).
    pub use_suffix_video: bool,
    /// Whether to overwrite output video files (kept for compatibility).
    pub overwrite_video: bool,
    /// Custom suffix for output video filenames.
    pub suffix_video: String,
    /// Whether output audio filenames use a suffix (disabled by default).
    pub use_suffix_audio: bool,
    /// Whether to overwrite output audio files (kept for compatibility).
    pub overwrite_audio: bool,
    /// Custom suffix for output audio filenames.
    pub suffix_audio: String,
    /// Whether output document filenames use a suffix (disabled by default).
    pub use_suffix_document: bool,
    /// Whether to overwrite output document files (kept for compatibility).
    pub overwrite_document: bool,
    /// Custom suffix for output document filenames.
    pub suffix_document: String,
    /// Whether output image filenames use a suffix (disabled by default).
    pub use_suffix_image: bool,
    /// Whether to overwrite output image files (kept for compatibility).
    pub overwrite_image: bool,
    /// Custom suffix for output image filenames.
    pub suffix_image: String,
    /// Active category tab in Converter (`0..=4`, where `4` is shared settings).
    pub converter_active_category: i32,
    /// Active left pane in Converter (`"files"` or `"logs"`).
    pub converter_left_pane: String,
    /// Last output directory in Converter.
    pub converter_target_directory: String,
    /// Whether to save converted files alongside each original file.
    pub converter_save_alongside_original: bool,
    /// Whether shared concurrency setting is enabled for all categories.
    pub converter_shared_concurrency_enabled: bool,
    /// Shared number of concurrent jobs (`0` = Auto, `1..=8`).
    pub converter_shared_concurrency: i32,
    /// Concurrent video conversion jobs (`0` = Auto, `1..=8`).
    pub converter_concurrency_video: i32,
    /// Concurrent audio conversion jobs (`0` = Auto, `1..=8`).
    pub converter_concurrency_audio: i32,
    /// Concurrent document conversion jobs (`0` = Auto, `1..=8`).
    pub converter_concurrency_document: i32,
    /// Concurrent image conversion jobs (`0` = Auto, `1..=8`).
    pub converter_concurrency_image: i32,
    /// Whether shared filename suffix setting is enabled for all categories.
    pub converter_shared_suffix_enabled: bool,
    /// Whether the shared output filename suffix is enabled.
    pub use_suffix_shared: bool,
    /// Shared suffix for output filenames.
    pub suffix_shared: String,

    /// Download mode (`0` = video+audio, `1` = audio only, `2` = video+subtitles).
    pub download_type_index: i32,
    /// Video download quality index.
    pub download_quality_index: i32,
    /// Audio format index in Downloader.
    pub download_audio_format_index: i32,
    /// Whether to use browser cookies.
    pub use_browser_cookies: bool,
    /// Selected browser index for cookies.
    pub selected_browser_index: i32,
    /// Whether to embed metadata and cover art into the downloaded file.
    pub embed_metadata: bool,
    /// Whether preset authentication is enabled.
    pub is_auth_enabled: bool,
    /// Whether to pack downloaded subtitles into MKV.
    pub downloader_pack_subs_into_mkv: bool,
    /// Active info panel tab in Downloader (`"info"` or `"logs"`).
    pub downloader_info_tab: String,
    /// Active left pane tab in Downloader (`"formats"`, `"logs"`, or `"guide"`).
    pub downloader_left_pane: String,
    /// Last output directory in Downloader.
    pub downloader_output_directory: String,

    /// Whether to extract video streams in Extractor.
    pub extract_video: bool,
    /// Whether to extract audio tracks in Extractor.
    pub extract_audio: bool,
    /// Whether to extract subtitles in Extractor.
    pub extract_subtitles: bool,
    /// Whether to extract fonts/attachments in Extractor.
    pub extract_fonts: bool,
    /// Whether to mux extracted streams into containers.
    pub pack_to_containers: bool,
    /// Whether to create a subfolder for extracted files.
    pub create_subfolder: bool,
    /// Active left pane in Extractor (`"files"`, `"tree"`, or `"logs"`).
    pub extractor_left_pane: String,
    /// Last output directory in Extractor.
    pub extractor_output_directory: String,
    /// Whether to save extracted streams alongside each original file.
    pub extractor_save_alongside_original: bool,

    /// Persisted Transcoder options and tab state.
    pub transcoder_options: TranscodeOptions,
    /// Active settings tab in Transcoder (`"encoding"`, `"filters"`, `"streams"`, `"output"`).
    pub transcoder_settings_tab: String,
    /// Active left pane in Transcoder (`"files"`, `"logs"`, `"guide"`).
    pub transcoder_left_pane: String,

    /// Persisted Photo Master options and tab state.
    pub photo_master_options: PhotoMasterOptions,
    /// Active settings tab in Photo Master (`"geometry"`, `"compression"`, `"output"`).
    pub photo_master_settings_tab: String,
    /// Active left pane in Photo Master (`"files"`, `"logs"`, `"guide"`).
    pub photo_master_left_pane: String,

    /// Persisted Background Remover options.
    pub background_remover_options: BackgroundRemoverOptions,
    /// Active settings tab in Background Remover (`"model"`, `"output"`, `"edges"`).
    pub background_remover_settings_tab: String,
    /// Active left pane in Background Remover (`"files"`, `"logs"`, `"guide"`).
    pub background_remover_left_pane: String,

    /// Saved window width.
    pub window_width: i32,
    /// Saved window height.
    pub window_height: i32,
    /// Saved window X coordinate (`-1` = unset).
    pub window_x: i32,
    /// Saved window Y coordinate (`-1` = unset).
    pub window_y: i32,
    /// Whether to persist main window size and position across launches.
    pub remember_window_size: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: 0,
            app_name: DEFAULT_APP_NAME.to_owned(),
            language: default_language(),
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
            downloader_left_pane: "formats".to_owned(),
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
            transcoder_options: default_persisted_transcode_options(),
            transcoder_settings_tab: "encoding".to_owned(),
            transcoder_left_pane: "files".to_owned(),
            photo_master_options: PhotoMasterOptions::default(),
            photo_master_settings_tab: "geometry".to_owned(),
            photo_master_left_pane: "files".to_owned(),
            background_remover_options: BackgroundRemoverOptions::default(),
            background_remover_settings_tab: "model".to_owned(),
            background_remover_left_pane: "files".to_owned(),
            window_width: 0,
            window_height: 0,
            window_x: -1,
            window_y: -1,
            remember_window_size: false,
        }
    }
}

impl AppSettings {
    /// Normalizes the application name, falling back to [`DEFAULT_APP_NAME`] when blank.
    pub fn set_app_name(&mut self, value: &str) {
        let trimmed = value.trim();
        self.app_name = if trimmed.is_empty() {
            DEFAULT_APP_NAME.to_owned()
        } else {
            trimmed.to_owned()
        };
    }

    /// Runs sequential schema migration from versions 0/1/2 up to [`CURRENT_SCHEMA_VERSION`]
    /// and clamps theme/backdrop indices and numeric settings to valid bounds.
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
        self.language = if self.language.trim().eq_ignore_ascii_case("en") {
            "en".to_owned()
        } else {
            default_language()
        };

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
        if !["files", "logs", "guide"].contains(&self.converter_left_pane.as_str()) {
            self.converter_left_pane = "files".to_owned();
        }
        if self.downloader_info_tab != "info" && self.downloader_info_tab != "logs" {
            self.downloader_info_tab = "info".to_owned();
        }
        if !["formats", "logs", "guide"].contains(&self.downloader_left_pane.as_str()) {
            self.downloader_left_pane = "formats".to_owned();
        }
        if !["files", "tree", "logs", "guide"].contains(&self.extractor_left_pane.as_str()) {
            self.extractor_left_pane = "tree".to_owned();
        }
        if !["encoding", "filters", "streams", "output"]
            .contains(&self.transcoder_settings_tab.as_str())
        {
            self.transcoder_settings_tab = "encoding".to_owned();
        }
        if !["files", "logs", "guide"].contains(&self.transcoder_left_pane.as_str()) {
            self.transcoder_left_pane = "files".to_owned();
        }
        self.transcoder_options.max_concurrent = self.transcoder_options.max_concurrent.clamp(1, 4);
        if !["geometry", "compression", "output"].contains(&self.photo_master_settings_tab.as_str())
        {
            self.photo_master_settings_tab = "geometry".to_owned();
        }
        if !["files", "logs", "guide"].contains(&self.photo_master_left_pane.as_str()) {
            self.photo_master_left_pane = "files".to_owned();
        }
        self.photo_master_options.sanitize();
        if !["model", "output", "edges"].contains(&self.background_remover_settings_tab.as_str()) {
            self.background_remover_settings_tab = "model".to_owned();
        }
        if !["files", "logs", "guide"].contains(&self.background_remover_left_pane.as_str()) {
            self.background_remover_left_pane = "files".to_owned();
        }
        self.background_remover_options.sanitize();
        self.selected_browser_index = self.selected_browser_index.clamp(0, 6);
    }
}

fn default_persisted_transcode_options() -> TranscodeOptions {
    TranscodeOptions {
        save_alongside_original: false,
        ..TranscodeOptions::default()
    }
}

/// Thread-safe manager for reading and persisting application settings.
pub struct SettingsStore {
    file_path: PathBuf,
    temp_dir: PathBuf,
    state: Mutex<VersionedSettings>,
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
    /// Creates the settings store and immediately loads/migrates `settings.json`.
    #[must_use]
    pub fn load(app_paths: &Arc<dyn AppPaths>) -> Self {
        let file_path = app_paths.data_directory().join(SETTINGS_FILE_NAME);
        let temp_dir = app_paths.temp_directory().to_path_buf();
        let initial = load_from_disk(&file_path);

        Self {
            file_path,
            temp_dir,
            state: Mutex::new(VersionedSettings {
                settings: initial,
                revision: 0,
            }),
            persistence: Mutex::new(()),
        }
    }

    /// Returns the path to the temporary files directory.
    #[must_use]
    pub fn temp_directory(&self) -> &Path {
        &self.temp_dir
    }

    /// Returns a current snapshot of the settings.
    #[must_use]
    pub fn snapshot(&self) -> AppSettings {
        self.snapshot_with_revision().0
    }

    /// Returns a current snapshot of the settings together with its monotonic revision.
    #[must_use]
    pub fn snapshot_with_revision(&self) -> (AppSettings, u64) {
        self.state
            .lock()
            .map(|guard| (guard.settings.clone(), guard.revision))
            .unwrap_or_else(|_| (AppSettings::default(), 0))
    }

    /// Updates settings in memory without immediately writing to disk (for frequent window events).
    pub fn update_in_memory<F>(&self, mutator: F)
    where
        F: FnOnce(&mut AppSettings),
    {
        let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
        mutator(&mut guard.settings);
        guard.settings.migrate_and_sanitize();
    }

    /// Atomically applies a settings update, sanitizes values, and saves to disk.
    pub fn update<F>(&self, mutator: F) -> Result<AppSettings>
    where
        F: FnOnce(&mut AppSettings),
    {
        self.update_with_revision(mutator)
            .map(|(updated, _)| updated)
    }

    /// Atomically applies a settings update, saves to disk, and returns the new revision.
    pub fn update_with_revision<F>(&self, mutator: F) -> Result<(AppSettings, u64)>
    where
        F: FnOnce(&mut AppSettings),
    {
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let previous = self.snapshot();
        let mut updated = previous.clone();
        mutator(&mut updated);
        updated.migrate_and_sanitize();
        self.save_snapshot(&updated)?;
        Ok(self.commit_saved_snapshot(&previous, updated))
    }

    /// Merges client changes into the current state, rejecting conflicting field edits.
    pub fn merge_snapshot(
        &self,
        base: &AppSettings,
        incoming: &AppSettings,
    ) -> Result<AppSettings> {
        self.merge_snapshot_with_revision(base, incoming)
            .map(|(updated, _)| updated)
    }

    /// Merges client changes into the current state and returns the committed revision.
    pub fn merge_snapshot_with_revision(
        &self,
        base: &AppSettings,
        incoming: &AppSettings,
    ) -> Result<(AppSettings, u64)> {
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let previous = self.snapshot();
        let encode = |settings: &AppSettings| {
            serde_json::to_value(settings)
                .map_err(|err| crate::MelcoraError::InvalidInput(err.to_string()))
        };
        let base_value = encode(base)?;
        let incoming_value = encode(incoming)?;
        let mut merged = encode(&previous)?;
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
                        "Setting '{key}' was modified in another window; refresh the screen"
                    )));
                }
                target.insert(key.clone(), value.clone());
            }
        }
        let mut updated: AppSettings = serde_json::from_value(merged)
            .map_err(|err| crate::MelcoraError::InvalidInput(err.to_string()))?;
        updated.migrate_and_sanitize();
        self.save_snapshot(&updated)?;
        Ok(self.commit_saved_snapshot(&previous, updated))
    }

    // Window geometry may change while a worker persists the snapshot. Keep those newer
    // in-memory values without holding the state mutex during any filesystem operation.
    fn commit_saved_snapshot(
        &self,
        previous: &AppSettings,
        mut updated: AppSettings,
    ) -> (AppSettings, u64) {
        let mut current = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if current.settings.window_width != previous.window_width {
            updated.window_width = current.settings.window_width;
        }
        if current.settings.window_height != previous.window_height {
            updated.window_height = current.settings.window_height;
        }
        if current.settings.window_x != previous.window_x {
            updated.window_x = current.settings.window_x;
        }
        if current.settings.window_y != previous.window_y {
            updated.window_y = current.settings.window_y;
        }
        current.revision = current.revision.saturating_add(1);
        current.settings = updated.clone();
        (updated, current.revision)
    }

    /// Saves the current settings to `settings.json` via atomic rename.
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
            warn!(error = %err, path = %file_path.display(), "Failed to read settings file");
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
                "Settings file is corrupted; creating backup and applying defaults"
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
        warn!(error = %err, "Failed to create backup of corrupted settings file");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_write_allows_geometry_updates_and_preserves_them()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let paths: Arc<dyn AppPaths> = Arc::new(crate::PortablePaths::from_base_dir(dir.path()));
        let store = Arc::new(SettingsStore::load(&paths));
        let writer_store = store.clone();
        let (entered, waiting) = std::sync::mpsc::channel();
        let (release, resume) = std::sync::mpsc::channel();
        let writer = std::thread::spawn(move || {
            writer_store.update(|cfg| {
                cfg.language = "en".into();
                let _ = entered.send(());
                let _ = resume.recv();
            })
        });
        waiting.recv_timeout(std::time::Duration::from_secs(2))?;
        let geometry_store = store.clone();
        let (sent, received) = std::sync::mpsc::channel();
        let geometry = std::thread::spawn(move || {
            geometry_store.update_in_memory(|cfg| cfg.window_width = 1500);
            let _ = sent.send(());
        });
        let responsive = received
            .recv_timeout(std::time::Duration::from_millis(200))
            .is_ok();
        release.send(())?;
        writer.join().map_err(|_| "Writer panicked")??;
        geometry.join().map_err(|_| "Geometry worker panicked")?;
        assert!(
            responsive,
            "Geometry must not wait for settings persistence"
        );
        assert_eq!(store.snapshot().window_width, 1500);
        assert_eq!(store.snapshot().language, "en");
        Ok(())
    }

    #[test]
    fn failed_update_preserves_previous_snapshot() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths: Arc<dyn AppPaths> = Arc::new(crate::PortablePaths::from_base_dir(dir.path()));
        let store = SettingsStore::load(&paths);
        let previous = store.snapshot();
        if store.file_path.is_file() {
            fs::remove_file(&store.file_path)?;
        }
        fs::create_dir(&store.file_path)?;
        assert!(store.update(|cfg| cfg.language = "en".into()).is_err());
        assert_eq!(store.snapshot().language, previous.language);
        Ok(())
    }

    #[test]
    fn migrate_and_sanitize_normalizes_language_with_ru_fallback() {
        let mut settings = AppSettings {
            language: " EN ".to_owned(),
            ..Default::default()
        };
        settings.migrate_and_sanitize();
        assert_eq!(settings.language, "en");

        settings.language = "ru".to_owned();
        settings.migrate_and_sanitize();
        assert_eq!(settings.language, "ru");

        settings.language = "fr".to_owned();
        settings.migrate_and_sanitize();
        assert_eq!(settings.language, "ru");

        settings.language = "   ".to_owned();
        settings.migrate_and_sanitize();
        assert_eq!(settings.language, "ru");
    }

    #[test]
    fn transcoder_and_guide_pane_settings_roundtrip_across_reloads() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths: Arc<dyn AppPaths> = Arc::new(crate::PortablePaths::from_base_dir(dir.path()));
        let store = SettingsStore::load(&paths);
        store.update(|cfg| {
            cfg.transcoder_settings_tab = "filters".into();
            cfg.transcoder_left_pane = "guide".into();
            cfg.converter_left_pane = "guide".into();
            cfg.extractor_left_pane = "guide".into();
            cfg.transcoder_options.rate_control = "lossless".into();
            cfg.transcoder_options.crop_black_bars = true;
            cfg.transcoder_options.audio_normalize_mode = "ebu".into();
            cfg.transcoder_options.accelerator = "nvenc".into();
            cfg.photo_master_settings_tab = "compression".into();
            cfg.photo_master_left_pane = "guide".into();
            cfg.photo_master_options.compression_mode = "targetSize".into();
            cfg.photo_master_options.target_size_kb = 420;
            cfg.photo_master_options.crop_black_bars = true;
            cfg.background_remover_settings_tab = "edges".into();
            cfg.background_remover_left_pane = "guide".into();
            cfg.background_remover_options.model = "birefnet-general-lite".into();
            cfg.background_remover_options.output_mode = "solid".into();
            cfg.background_remover_options.alpha_matting = true;
        })?;

        let reloaded = SettingsStore::load(&paths).snapshot();
        assert_eq!(reloaded.transcoder_settings_tab, "filters");
        assert_eq!(reloaded.transcoder_left_pane, "guide");
        assert_eq!(reloaded.converter_left_pane, "guide");
        assert_eq!(reloaded.extractor_left_pane, "guide");
        assert_eq!(reloaded.transcoder_options.rate_control, "lossless");
        assert!(reloaded.transcoder_options.crop_black_bars);
        assert_eq!(reloaded.transcoder_options.audio_normalize_mode, "ebu");
        assert_eq!(reloaded.transcoder_options.accelerator, "nvenc");
        assert_eq!(reloaded.photo_master_settings_tab, "compression");
        assert_eq!(reloaded.photo_master_left_pane, "guide");
        assert_eq!(reloaded.photo_master_options.compression_mode, "targetSize");
        assert_eq!(reloaded.photo_master_options.target_size_kb, 420);
        assert!(reloaded.photo_master_options.crop_black_bars);
        assert_eq!(reloaded.background_remover_settings_tab, "edges");
        assert_eq!(reloaded.background_remover_left_pane, "guide");
        assert_eq!(
            reloaded.background_remover_options.model,
            "birefnet-general-lite"
        );
        assert_eq!(reloaded.background_remover_options.output_mode, "solid");
        assert!(reloaded.background_remover_options.alpha_matting);
        Ok(())
    }

    #[test]
    fn settings_revision_increments_monotonically_on_committed_writes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths: Arc<dyn AppPaths> = Arc::new(crate::PortablePaths::from_base_dir(dir.path()));
        let store = SettingsStore::load(&paths);
        let (initial, rev0) = store.snapshot_with_revision();
        assert_eq!(rev0, 0);

        let (updated, rev1) =
            store.update_with_revision(|cfg| cfg.extractor_output_directory = "out_a".into())?;
        assert_eq!(rev1, 1);
        assert_eq!(updated.extractor_output_directory, "out_a");

        let mut next = updated.clone();
        next.extractor_output_directory = "out_b".into();
        let (merged, rev2) = store.merge_snapshot_with_revision(&updated, &next)?;
        assert_eq!(rev2, 2);
        assert_eq!(merged.extractor_output_directory, "out_b");

        let mut conflicting = initial.clone();
        conflicting.extractor_output_directory = "stale_out".into();
        assert!(
            store
                .merge_snapshot_with_revision(&initial, &conflicting)
                .is_err()
        );

        let (current, rev_after_err) = store.snapshot_with_revision();
        assert_eq!(rev_after_err, 2);
        assert_eq!(current.extractor_output_directory, "out_b");
        Ok(())
    }
}
