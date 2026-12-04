//! Сборка дополнительных аргументов `yt-dlp`, подготовка временного `.netrc`
//! и форматирование прогресса и размеров загрузки.

use crate::VideoFormat;
use crate::auth::AuthStore;
use crate::write_netrc;
use std::path::Path;
use tracing::warn;

/// Аргументы с владением временными файлами на всё время операции.
pub struct PreparedFlags {
    /// Дополнительные аргументы yt-dlp в совместимом строковом представлении.
    pub flags: String,
    _netrc: Option<super::netrc::NetrcGuard>,
}

/// Подготавливает авторизацию, удаляемую вместе с результатом этой функции.
pub fn prepare_extra_flags(
    temp_dir: &Path,
    auth_store: &AuthStore,
    is_auth_enabled: bool,
    use_browser_cookies: bool,
    selected_browser_index: i32,
) -> crate::Result<PreparedFlags> {
    let mut parts = Vec::new();
    let netrc = if is_auth_enabled {
        let preset = auth_store.selected_preset().ok_or_else(|| crate::MelcoraError::InvalidInput(
            "Выбранный пароль авторизации недоступен. Восстановите мастер-ключ или введите пароль заново.".to_owned()
        ))?;
        let guard =
            super::netrc::NetrcGuard::new(temp_dir, &preset.url, &preset.login, &preset.password)?;
        parts.push(netrc_flag(guard.path()));
        Some(guard)
    } else {
        None
    };
    if use_browser_cookies {
        parts.push(format!(
            "--cookies-from-browser {}",
            resolve_browser_name(selected_browser_index)
        ));
    }
    Ok(PreparedFlags {
        flags: parts.join(" "),
        _netrc: netrc,
    })
}

/// Формирует флаги скачивания с автоматическим удалением учётных данных.
pub fn prepare_download_flags(
    temp_dir: &Path,
    auth_store: &AuthStore,
    options: &DownloadFlagsOptions<'_>,
) -> crate::Result<PreparedFlags> {
    let mut prepared = prepare_extra_flags(
        temp_dir,
        auth_store,
        options.is_auth_enabled,
        options.use_browser_cookies,
        options.selected_browser_index,
    )?;
    let mut plain_options = options.clone();
    plain_options.is_auth_enabled = false;
    plain_options.use_browser_cookies = false;
    let plain = build_download_flags(temp_dir, auth_store, &plain_options);
    prepared.flags = format!("{plain} {}", prepared.flags);
    Ok(prepared)
}

const BROWSER_NAMES: &[&str] = &[
    "chrome", "edge", "firefox", "opera", "safari", "vivaldi", "brave",
];

fn netrc_flag(path: &Path) -> String {
    let encoded = path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\'', "\\'");
    format!("--netrc-location \"{encoded}\"")
}

/// Параметры формирования дополнительных флагов скачивания `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadFlagsOptions<'a> {
    /// Режим загрузки (`0` — видео+аудио, `1` — только аудио, `2` — видео+субтитры).
    pub download_type_index: i32,
    /// Расширение выбранного видеоформата (`mp4`, `webm`, `mkv`), если есть.
    pub video_extension: Option<&'a str>,
    /// Код языка выбранных субтитров (например `"ru"`), если есть.
    pub subtitle_language: Option<&'a str>,
    /// Являются ли выбранные субтитры автосгенерированными.
    pub subtitle_is_auto: bool,
    /// Упаковывать ли субтитры внутрь MKV.
    pub pack_subs_into_mkv: bool,
    /// Встраивать ли метаданные и обложку в итоговый файл.
    pub embed_metadata: bool,
    /// Включена ли авторизация сохранённым пресетом.
    pub is_auth_enabled: bool,
    /// Использовать ли cookies из браузера.
    pub use_browser_cookies: bool,
    /// Индекс выбранного браузера.
    pub selected_browser_index: i32,
}

/// Возвращает строковый идентификатор аудиоформата для `--audio-format` `yt-dlp`.
#[must_use]
pub const fn audio_format_arg(download_audio_format_index: i32) -> &'static str {
    match download_audio_format_index {
        0 => "mp3",
        1 => "m4a",
        2 => "flac",
        _ => "mp3",
    }
}

/// Возвращает имя браузера для флага `--cookies-from-browser`.
/// Вне macOS индекс `4` (`safari`) безопасно переводится в `"chrome"`, так как Safari недоступен.
#[must_use]
pub fn resolve_browser_name(selected_browser_index: i32) -> &'static str {
    let raw = usize::try_from(selected_browser_index)
        .ok()
        .and_then(|idx| BROWSER_NAMES.get(idx).copied())
        .unwrap_or("chrome");
    #[cfg(not(target_os = "macos"))]
    if raw == "safari" {
        warn!("Браузер Safari недоступен на этой ОС — для cookies выбран Chrome");
        return "chrome";
    }
    raw
}

/// Формирует полную строку дополнительных флагов `yt-dlp` для команды скачивания.
#[must_use]
pub fn build_download_flags(
    data_dir: &Path,
    auth_store: &AuthStore,
    options: &DownloadFlagsOptions<'_>,
) -> String {
    let mut parts = vec!["--concurrent-fragments 4".to_string()];

    let auth_and_cookies = build_extra_flags(
        data_dir,
        auth_store,
        options.is_auth_enabled,
        options.use_browser_cookies,
        options.selected_browser_index,
    );
    if !auth_and_cookies.is_empty() {
        parts.push(auth_and_cookies);
    }

    if let Some(ext) = options.video_extension {
        let lower = ext.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "mp4" | "webm" | "mkv")
            && !(options.download_type_index == 2 && options.pack_subs_into_mkv)
        {
            parts.push(format!("--merge-output-format {lower}"));
        }
    }

    if options.download_type_index == 2 {
        if let Some(lang) = options.subtitle_language.filter(|s| !s.trim().is_empty()) {
            let sub_flag = if options.subtitle_is_auto {
                "--write-auto-subs"
            } else {
                "--write-subs"
            };
            parts.push(format!("{sub_flag} --sub-langs {}", lang.trim()));
        } else {
            parts.push("--write-subs --write-auto-subs --sub-langs all".to_string());
        }
        parts.push("--convert-subs srt".to_string());

        if options.pack_subs_into_mkv {
            parts.push("--merge-output-format mkv --embed-subs".to_string());
        }
    }

    if options.embed_metadata {
        parts.push(
            "--embed-metadata --embed-thumbnail --convert-thumbnails jpg --postprocessor-args \"ThumbnailsConvertor:-q:v 1\""
                .to_string(),
        );
    }

    parts.join(" ")
}

/// Формирует строку дополнительных флагов `yt-dlp` для анализа URL (авторизация + cookies).
#[must_use]
pub fn build_extra_flags(
    data_dir: &Path,
    auth_store: &AuthStore,
    is_auth_enabled: bool,
    use_browser_cookies: bool,
    selected_browser_index: i32,
) -> String {
    let mut parts = Vec::new();

    if is_auth_enabled && let Some(preset) = auth_store.selected_preset() {
        let valid = !preset.url.trim().is_empty()
            && !preset.login.trim().is_empty()
            && !preset.password.trim().is_empty();
        if valid {
            match write_netrc(data_dir, &preset.url, &preset.login, &preset.password) {
                Ok(netrc_path) => {
                    parts.push(netrc_flag(&netrc_path));
                }
                Err(err) => {
                    warn!(
                        "Не удалось подготовить файл учётных данных для {}: {err}",
                        crate::process::buffer::redact_url(&preset.url)
                    );
                }
            }
        }
    }

    if use_browser_cookies {
        parts.push(format!(
            "--cookies-from-browser {}",
            resolve_browser_name(selected_browser_index)
        ));
    }

    parts.join(" ")
}

/// Форматирует строку прогресса скачивания (`"120.50 MiB / ~1.50GiB"`).
#[must_use]
pub fn format_download_progress(percent: f64, total_size: &str) -> String {
    let trimmed = total_size.trim();
    if trimmed.is_empty() {
        return "--".to_string();
    }

    if let Some((total_val, unit)) = parse_size_number_and_unit(trimmed) {
        let downloaded = total_val * (percent.clamp(0.0, 100.0) / 100.0);
        return format!("{downloaded:.2} {unit} / {trimmed}");
    }

    format!("{percent:.1}% из {trimmed}")
}

/// Оценивает суммарный размер загрузки выбранных видео- и аудиодорожек в мегабайтах.
#[must_use]
pub fn estimate_total_size_mb(video: Option<&VideoFormat>, audio: Option<&VideoFormat>) -> f64 {
    let v_mb = video.map_or(0.0, |fmt| parse_size_to_mb(&fmt.file_size));
    let a_mb = audio.map_or(0.0, |fmt| parse_size_to_mb(&fmt.file_size));
    v_mb + a_mb
}

fn parse_size_to_mb(size_str: &str) -> f64 {
    let Some((value, unit)) = parse_size_number_and_unit(size_str.trim()) else {
        return 0.0;
    };
    let upper = unit.to_ascii_uppercase();
    if upper.starts_with('G') {
        value * 1024.0
    } else if upper.starts_with('K') {
        value / 1024.0
    } else {
        value
    }
}

fn parse_size_number_and_unit(input: &str) -> Option<(f64, String)> {
    let cleaned = input.trim().trim_start_matches('~').trim();
    let mut num_end = 0usize;
    for (idx, ch) in cleaned.char_indices() {
        if ch.is_ascii_digit() || ch == '.' {
            num_end = idx + ch.len_utf8();
        } else {
            break;
        }
    }

    if num_end == 0 {
        return None;
    }

    let num = cleaned[..num_end].parse::<f64>().ok()?;
    let unit: String = cleaned[num_end..]
        .trim()
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect();
    if unit.is_empty() {
        return None;
    }

    Some((num, unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_browser_name_maps_indices_and_adapts_safari_by_os() {
        assert_eq!(resolve_browser_name(0), "chrome");
        assert_eq!(resolve_browser_name(2), "firefox");
        assert_eq!(resolve_browser_name(6), "brave");
        #[cfg(target_os = "macos")]
        assert_eq!(resolve_browser_name(4), "safari");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(resolve_browser_name(4), "chrome");
    }
}
