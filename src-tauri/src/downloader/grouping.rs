//! Группировка и сортировка форматов видео, аудиодорожек (с приоритетом русского языка)
//! и авторских субтитров из метаданных `yt-dlp`.

use crate::{SubtitleFormatGroup, VideoFormat, VideoFormatGroup, VideoMetadata};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const SERVICE_AUDIO_NOTES: &[&str] = &["audio only", "tiny", "medium", "low", "high", "default"];

/// Сгруппированные и отсортированные списки форматов ролика для UI загрузчика.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GroupedMediaFormats {
    /// Группы видеоформатов от 720p и выше, отсортированные по убыванию качества.
    pub video_groups: Vec<VideoFormatGroup>,
    /// Группы аудиодорожек, с русскими дорожками в приоритете и нумерацией дубликатов.
    pub audio_groups: Vec<VideoFormatGroup>,
    /// Группы авторских субтитров (заполняются, если присутствуют русские авторские субтитры).
    pub subtitle_groups: Vec<SubtitleFormatGroup>,
    /// Индекс приоритетной группы видео по умолчанию.
    pub default_video_index: Option<usize>,
    /// Индекс приоритетной группы аудио по умолчанию (с учётом приоритета `ru`).
    pub default_audio_index: Option<usize>,
    /// Индекс приоритетной группы субтитров по умолчанию (с учётом приоритета `ru`).
    pub default_subtitle_index: Option<usize>,
}

/// Группирует доступные видео-, аудио- и субтитровые форматы из [`VideoMetadata`].
#[must_use]
pub fn group_formats(metadata: &VideoMetadata) -> GroupedMediaFormats {
    let video_groups = build_video_groups(&metadata.formats);
    let audio_groups = build_audio_groups(&metadata.formats);
    let subtitle_groups = build_subtitle_groups(metadata);

    let default_video_index = (!video_groups.is_empty()).then_some(0);
    let default_audio_index = audio_groups
        .iter()
        .position(|group| {
            contains_ignore_ascii_case(&group.quality, "Русский")
                || group
                    .formats
                    .iter()
                    .any(|fmt| starts_with_ignore_ascii_case(&fmt.language, "ru"))
        })
        .or_else(|| (!audio_groups.is_empty()).then_some(0));

    let default_subtitle_index = subtitle_groups
        .iter()
        .position(|group| starts_with_ignore_ascii_case(&group.language_code, "ru"))
        .or_else(|| (!subtitle_groups.is_empty()).then_some(0));

    GroupedMediaFormats {
        video_groups,
        audio_groups,
        subtitle_groups,
        default_video_index,
        default_audio_index,
        default_subtitle_index,
    }
}

fn build_video_groups(formats: &[VideoFormat]) -> Vec<VideoFormatGroup> {
    let mut by_label: BTreeMap<String, Vec<VideoFormat>> = BTreeMap::new();
    for fmt in formats {
        if fmt.video_codec == "none" {
            continue;
        }
        let label = video_quality_label(fmt);
        if parse_quality_for_sort(&label) < 720 {
            continue;
        }
        by_label.entry(label).or_default().push(fmt.clone());
    }

    let mut groups: Vec<VideoFormatGroup> = by_label
        .into_iter()
        .map(|(label, mut list)| {
            list.reverse();
            VideoFormatGroup::new(label, list, false)
        })
        .collect();

    groups.sort_by(|a, b| {
        parse_quality_for_sort(&b.quality).cmp(&parse_quality_for_sort(&a.quality))
    });
    groups
}

fn build_audio_groups(formats: &[VideoFormat]) -> Vec<VideoFormatGroup> {
    let mut grouped: BTreeMap<String, Vec<VideoFormat>> = BTreeMap::new();
    let mut order_keys = Vec::new();

    for fmt in formats {
        if fmt.video_codec != "none" || fmt.audio_codec == "none" {
            continue;
        }
        let key = audio_track_group_key(fmt);
        if !grouped.contains_key(&key) {
            order_keys.push(key.clone());
        }
        grouped.entry(key).or_default().push(fmt.clone());
    }

    let mut audio_groups: Vec<VideoFormatGroup> = order_keys
        .into_iter()
        .filter_map(|key| {
            let mut list = grouped.remove(&key)?;
            let name = list
                .first()
                .map_or_else(|| "audio".to_string(), audio_track_name);
            list.reverse();
            Some(VideoFormatGroup::new(name, list, true))
        })
        .collect();

    audio_groups.sort_by(|a, b| {
        let a_ru = a
            .formats
            .iter()
            .any(|fmt| normalize_language_code(&fmt.language) == "ru");
        let b_ru = b
            .formats
            .iter()
            .any(|fmt| normalize_language_code(&fmt.language) == "ru");
        b_ru.cmp(&a_ru).then_with(|| a.quality.cmp(&b.quality))
    });

    disambiguate_duplicate_names(&mut audio_groups);
    audio_groups
}

fn disambiguate_duplicate_names(groups: &mut [VideoFormatGroup]) {
    let mut name_counts: BTreeMap<String, usize> = BTreeMap::new();
    for group in groups.iter() {
        *name_counts.entry(group.quality.clone()).or_insert(0) += 1;
    }

    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for group in groups.iter_mut() {
        if name_counts.get(&group.quality).copied().unwrap_or(0) <= 1 {
            continue;
        }
        let next_idx = seen.entry(group.quality.clone()).or_insert(0);
        *next_idx += 1;
        group.quality = format!("{} #{next_idx}", group.quality);
    }
}

fn build_subtitle_groups(metadata: &VideoMetadata) -> Vec<SubtitleFormatGroup> {
    let has_russian_subs = metadata.subtitles.iter().any(|sub| {
        !sub.is_auto_generated && starts_with_ignore_ascii_case(&sub.language_code, "ru")
    });
    if !has_russian_subs {
        return Vec::new();
    }

    let mut by_lang: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for sub in &metadata.subtitles {
        if sub.is_auto_generated {
            continue;
        }
        by_lang
            .entry(sub.language_code.clone())
            .or_default()
            .push(sub.clone());
    }

    let mut groups: Vec<SubtitleFormatGroup> = by_lang
        .into_iter()
        .map(|(lang, list)| SubtitleFormatGroup::new(lang, list))
        .collect();

    groups.sort_by(|a, b| {
        let a_ru = starts_with_ignore_ascii_case(&a.language_code, "ru");
        let b_ru = starts_with_ignore_ascii_case(&b.language_code, "ru");
        b_ru.cmp(&a_ru)
    });
    groups
}

/// Извлекает числовое качество (например, `"1080p60"` -> `1080`) для сортировки и фильтрации.
#[must_use]
pub fn parse_quality_for_sort(quality: &str) -> u32 {
    let trimmed = quality.trim();
    if trimmed.is_empty() {
        return 0;
    }

    let mut digits = String::new();
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }

    digits.parse::<u32>().unwrap_or(0)
}

/// Определяет метку качества видео (например `"1080p"`, `"1080p60"`) по полям формата.
#[must_use]
pub fn video_quality_label(format: &VideoFormat) -> String {
    let note = format.note.trim();
    if !note.is_empty() {
        if is_exact_p_label(note) {
            return note.to_string();
        }
        if let Some(prefix) = extract_leading_p_label(note) {
            return prefix;
        }
    }

    if let Some((_w, height)) = format.resolution.split_once('x')
        && let Ok(h) = height.trim().parse::<u32>()
    {
        return format!("{h}p");
    }

    if !note.is_empty() {
        return note.to_string();
    }

    if !format.resolution.trim().is_empty() {
        return format.resolution.trim().to_string();
    }

    "Unknown".to_string()
}

/// Приводит код языка дорожки к каноническому 2-буквенному виду (`ru`, `en`, `ja` и др.).
#[must_use]
pub fn normalize_language_code(lang_code: &str) -> String {
    let trimmed = lang_code.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let code = trimmed.to_lowercase();
    if code.starts_with("ru") || code.contains("rus") {
        return "ru".to_string();
    }
    if code.starts_with("ja") || code.contains("jpn") || code.contains("japanese") {
        return "ja".to_string();
    }
    if code.starts_with("en") || code.contains("eng") || code.contains("english") {
        return "en".to_string();
    }
    if code.starts_with("de") || code.contains("ger") || code.contains("deu") {
        return "de".to_string();
    }
    if code.starts_with("fr") || code.contains("fre") || code.contains("fra") {
        return "fr".to_string();
    }
    if code.starts_with("es") || code.contains("spa") {
        return "es".to_string();
    }
    if code.starts_with("it") || code.contains("ita") {
        return "it".to_string();
    }
    if code.starts_with("zh") || code.contains("chi") || code.contains("zho") {
        return "zh".to_string();
    }
    if code.starts_with("ko") || code.contains("kor") {
        return "ko".to_string();
    }

    code.split('-').next().unwrap_or("").to_string()
}

/// Вычисляет ключ группировки аудиодорожки.
#[must_use]
pub fn audio_track_group_key(format: &VideoFormat) -> String {
    let lang = normalize_language_code(&format.language);
    let note = strip_service_note(&format.note);

    if !note.is_empty() {
        return format!("{lang}_{}", note.to_lowercase());
    }
    if !lang.is_empty() {
        return format!("{lang}_{}", format.format_id);
    }
    format.format_id.clone()
}

/// Формирует человекочитаемое имя аудиодорожки для списка форматов.
#[must_use]
pub fn audio_track_name(format: &VideoFormat) -> String {
    let lang = normalize_language_code(&format.language);
    let note = strip_service_note(&format.note);

    if !note.is_empty() && !lang.is_empty() {
        if note.eq_ignore_ascii_case(&lang) {
            return lang;
        }
        return format!("{note} ({lang})");
    }
    if !note.is_empty() {
        return note.to_string();
    }
    if !lang.is_empty() {
        return lang;
    }
    "audio".to_string()
}

fn strip_service_note(note: &str) -> &str {
    let trimmed = note.trim();
    if contains_ignore_ascii_case(trimmed, "dash")
        || SERVICE_AUDIO_NOTES
            .iter()
            .any(|item| trimmed.eq_ignore_ascii_case(item))
    {
        ""
    } else {
        trimmed
    }
}

fn is_exact_p_label(value: &str) -> bool {
    let Some(p_idx) = value.find('p') else {
        return false;
    };
    let head = &value[..p_idx];
    let tail = &value[p_idx + 1..];
    !head.is_empty()
        && head.bytes().all(|b| b.is_ascii_digit())
        && tail.bytes().all(|b| b.is_ascii_digit())
}

fn extract_leading_p_label(value: &str) -> Option<String> {
    let mut digits_end = 0usize;
    for (idx, ch) in value.char_indices() {
        if ch.is_ascii_digit() {
            digits_end = idx + 1;
        } else {
            break;
        }
    }
    if digits_end > 0 && value[digits_end..].starts_with('p') {
        Some(format!("{}p", &value[..digits_end]))
    } else {
        None
    }
}

fn starts_with_ignore_ascii_case(value: &str, prefix: &str) -> bool {
    value
        .as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    let n = needle.as_bytes();
    if n.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(n.len())
        .any(|window| window.eq_ignore_ascii_case(n))
}
