//! Enriches video metadata by parsing streaming manifests:
//! MPEG-DASH (`.mpd`), HLS (`.m3u8`), and Smooth Streaming (`.ism`/`.manifest`).

use crate::{VideoFormat, VideoMetadata};
use quick_xml::Reader;
use quick_xml::events::Event;
use regex::Regex;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::OnceLock;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use url::Url;

static EXTINF_REGEX: OnceLock<Option<Regex>> = OnceLock::new();
static BITRATE_DIGITS_REGEX: OnceLock<Option<Regex>> = OnceLock::new();

#[derive(Debug, Clone, Default)]
struct MpdRepInfo {
    fps: String,
    bandwidth: f64,
    label: String,
    language: String,
}

/// Fetches and parses a streaming manifest if `url` points to an MPD, M3U8, or ISM resource.
pub async fn enrich_if_manifest_url(
    http: &Client,
    url: &str,
    metadata: VideoMetadata,
    cancellation_token: &CancellationToken,
) -> VideoMetadata {
    let lower = url.to_ascii_lowercase();
    if lower.contains(".mpd") {
        fetch_and_enrich(
            http,
            url,
            metadata,
            "MPD",
            enrich_from_mpd_xml,
            cancellation_token,
        )
        .await
    } else if lower.contains(".m3u8") {
        fetch_and_enrich(
            http,
            url,
            metadata,
            "M3U8",
            enrich_from_m3u8_content,
            cancellation_token,
        )
        .await
    } else if lower.contains(".manifest") || lower.contains(".ism") {
        fetch_and_enrich(
            http,
            url,
            metadata,
            "Smooth Streaming",
            enrich_from_smooth_streaming_xml,
            cancellation_token,
        )
        .await
    } else {
        metadata
    }
}

async fn fetch_and_enrich<F>(
    http: &Client,
    url: &str,
    metadata: VideoMetadata,
    kind: &str,
    parser: F,
    cancellation_token: &CancellationToken,
) -> VideoMetadata
where
    F: FnOnce(&str, &str, VideoMetadata) -> VideoMetadata,
{
    info!(kind, "Starting metadata enrichment from streaming manifest");

    let fetch_fut = async {
        let resp = http.get(url).send().await?;
        let text = resp.text().await?;
        Ok::<String, reqwest::Error>(text)
    };

    let content = tokio::select! {
        biased;
        () = cancellation_token.cancelled() => return metadata,
        res = fetch_fut => match res {
            Ok(txt) if !txt.trim().is_empty() => txt,
            Ok(_) => return metadata,
            Err(err) => {
                warn!(error = %err, kind, "Failed to fetch manifest; using original metadata");
                return metadata;
            }
        }
    };

    parser(url, &content, metadata)
}

/// Pure function that enriches metadata from MPEG-DASH (`.mpd`) XML content.
#[must_use]
pub fn enrich_from_mpd_xml(url: &str, xml_content: &str, metadata: VideoMetadata) -> VideoMetadata {
    if xml_content.trim().is_empty() {
        return metadata;
    }

    let (duration_seconds, duration_str, rep_data) = parse_mpd(xml_content, &metadata.duration);

    let enriched_formats = metadata
        .formats
        .into_iter()
        .map(|mut format| {
            let key = format.format_id.to_ascii_lowercase();
            if let Some(data) = rep_data.get(&key) {
                if format.fps.is_empty() && !data.fps.is_empty() {
                    format.fps = data.fps.clone();
                }
                if !data.label.trim().is_empty() {
                    format.note = data.label.clone();
                }
                if !data.language.trim().is_empty() {
                    format.language = data.language.clone();
                }
                if is_unknown_size(&format.file_size) && duration_seconds > 0.0 {
                    let bps = if data.bandwidth > 0.0 {
                        data.bandwidth
                    } else {
                        parse_bitrate_from_text(&format.bitrate)
                    };
                    if bps > 0.0 {
                        format.file_size = estimate_size_mb(bps, duration_seconds);
                    }
                }
            }
            format
        })
        .collect();

    let title = if metadata.title == "manifest" || metadata.title.trim().is_empty() {
        "DASH Video Stream".to_owned()
    } else {
        metadata.title
    };

    VideoMetadata {
        title,
        channel: resolve_channel_from_url(url, &metadata.channel),
        duration: duration_str,
        formats: enriched_formats,
        ..metadata
    }
}

/// Pure function that enriches metadata from an HLS (`.m3u8`) playlist.
#[must_use]
pub fn enrich_from_m3u8_content(
    url: &str,
    m3u8_content: &str,
    metadata: VideoMetadata,
) -> VideoMetadata {
    if m3u8_content.trim().is_empty() {
        return metadata;
    }

    let mut duration_seconds = 0.0_f64;
    let mut duration_str = metadata.duration.clone();

    if let Some(regex) = EXTINF_REGEX
        .get_or_init(|| Regex::new(r"#EXTINF:([\d.]+)").ok())
        .as_ref()
    {
        let mut count = 0_usize;
        for caps in regex.captures_iter(m3u8_content) {
            if let Some(val) = caps.get(1).and_then(|m| m.as_str().parse::<f64>().ok()) {
                duration_seconds += val;
                count += 1;
            }
        }
        if count > 0 {
            duration_str = format_duration_seconds(duration_seconds);
        }
    }

    let enriched_formats = estimate_formats_size(metadata.formats, duration_seconds, true);
    let title = if is_generic_manifest_title(&metadata.title) {
        "HLS Video Stream".to_owned()
    } else {
        metadata.title
    };

    VideoMetadata {
        title,
        channel: resolve_channel_from_url(url, &metadata.channel),
        duration: duration_str,
        formats: enriched_formats,
        ..metadata
    }
}

/// Pure function that enriches metadata from Smooth Streaming (`.ism`/`.manifest`) XML.
#[must_use]
pub fn enrich_from_smooth_streaming_xml(
    url: &str,
    xml_content: &str,
    metadata: VideoMetadata,
) -> VideoMetadata {
    if xml_content.trim().is_empty() {
        return metadata;
    }

    let (duration_seconds, duration_str) = parse_smooth_duration(xml_content, &metadata.duration);
    let enriched_formats = estimate_formats_size(metadata.formats, duration_seconds, false);

    let title = if is_generic_manifest_title(&metadata.title) {
        "Smooth Streaming Video Stream".to_owned()
    } else {
        metadata.title
    };

    VideoMetadata {
        title,
        channel: resolve_channel_from_url(url, &metadata.channel),
        duration: duration_str,
        formats: enriched_formats,
        ..metadata
    }
}

fn parse_mpd(xml: &str, fallback_duration: &str) -> (f64, String, HashMap<String, MpdRepInfo>) {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut duration_seconds = 0.0_f64;
    let mut duration_str = fallback_duration.to_owned();
    let mut rep_map: HashMap<String, MpdRepInfo> = HashMap::new();

    let mut current_set_lang = String::new();
    let mut current_set_label = String::new();
    let mut in_adaptation_set = false;
    let mut in_label = false;
    let mut pending_reps: Vec<(String, String, f64)> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = e.local_name();
                let local = name.as_ref();
                if local.eq_ignore_ascii_case("MPD") {
                    if let Some(dur) = attr_value(e, "mediaPresentationDuration")
                        && let Some(secs) = parse_iso8601_duration(&dur)
                    {
                        duration_seconds = secs;
                        duration_str = format_duration_seconds(secs);
                    }
                } else if local.eq_ignore_ascii_case("AdaptationSet") {
                    in_adaptation_set = true;
                    current_set_lang = attr_value(e, "lang").unwrap_or_default();
                    current_set_label.clear();
                    pending_reps.clear();
                } else if in_adaptation_set && local.eq_ignore_ascii_case("Label") {
                    in_label = true;
                } else if in_adaptation_set && local.eq_ignore_ascii_case("Role") {
                    if current_set_label.is_empty()
                        && let Some(role) = attr_value(e, "value")
                        && role != "main"
                        && role != "alternate"
                    {
                        current_set_label = role;
                    }
                } else if in_adaptation_set && local.eq_ignore_ascii_case("Representation") {
                    collect_rep(e, &mut pending_reps);
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = e.local_name();
                let local = name.as_ref();
                if in_adaptation_set && local.eq_ignore_ascii_case("Role") {
                    if current_set_label.is_empty()
                        && let Some(role) = attr_value(e, "value")
                        && role != "main"
                        && role != "alternate"
                    {
                        current_set_label = role;
                    }
                } else if in_adaptation_set && local.eq_ignore_ascii_case("Representation") {
                    collect_rep(e, &mut pending_reps);
                }
            }
            Ok(Event::Text(ref t)) => {
                if in_label {
                    let txt = t.xml10_content();
                    let trimmed = txt.trim();
                    if !trimmed.is_empty() {
                        current_set_label = trimmed.to_owned();
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.local_name();
                let local = name.as_ref();
                if local.eq_ignore_ascii_case("Label") {
                    in_label = false;
                } else if local.eq_ignore_ascii_case("AdaptationSet") {
                    for (id, fps, bandwidth) in pending_reps.drain(..) {
                        rep_map.insert(
                            id.to_ascii_lowercase(),
                            MpdRepInfo {
                                fps,
                                bandwidth,
                                label: current_set_label.clone(),
                                language: current_set_lang.clone(),
                            },
                        );
                    }
                    in_adaptation_set = false;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    (duration_seconds, duration_str, rep_map)
}

fn collect_rep(
    e: &quick_xml::events::BytesStart<'_>,
    pending_reps: &mut Vec<(String, String, f64)>,
) {
    let Some(id) = attr_value(e, "id").filter(|s| !s.is_empty()) else {
        return;
    };
    let fps = attr_value(e, "frameRate")
        .map(|val| parse_mpd_frame_rate(&val))
        .unwrap_or_default();
    let bandwidth = attr_value(e, "bandwidth")
        .and_then(|val| val.parse::<f64>().ok())
        .unwrap_or(0.0);

    pending_reps.push((id, fps, bandwidth));
}

fn parse_smooth_duration(xml: &str, fallback_duration: &str) -> (f64, String) {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e) | Event::Empty(ref e)) => {
                let name = e.local_name();
                let local = name.as_ref();
                if local.eq_ignore_ascii_case("SmoothStreamingMedia") {
                    let duration_val =
                        attr_value(e, "Duration").and_then(|v| v.parse::<f64>().ok());
                    let time_scale = attr_value(e, "TimeScale")
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(10_000_000.0);
                    if let Some(dur) = duration_val
                        && time_scale > 0.0
                    {
                        let secs = dur / time_scale;
                        return (secs, format_duration_seconds(secs));
                    }
                    break;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    (0.0, fallback_duration.to_owned())
}

fn attr_value(e: &quick_xml::events::BytesStart<'_>, key: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            return attr
                .normalized_value(Default::default())
                .ok()
                .map(|s| s.into_owned());
        }
    }
    None
}

fn parse_mpd_frame_rate(raw: &str) -> String {
    if let Some((num_s, den_s)) = raw.split_once('/') {
        if let (Ok(num), Ok(den)) = (num_s.parse::<f64>(), den_s.parse::<f64>())
            && den > 0.0
        {
            let fps = ((num / den) * 100.0).round() / 100.0;
            return format!("{fps}fps");
        }
        return String::new();
    }

    match raw.parse::<f64>() {
        Ok(fps) => format!("{fps}fps"),
        Err(_) => String::new(),
    }
}

/// Parses an ISO-8601 duration string such as `PT2M30.5S`, `PT1H5M`, or `P1DT2H`.
fn parse_iso8601_duration(raw: &str) -> Option<f64> {
    let rest = raw.trim().strip_prefix('P')?;
    let (date_part, time_part) = match rest.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (rest, None),
    };

    let mut total_secs = 0.0_f64;
    let mut num_buf = String::new();

    for ch in date_part.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            num_buf.push(ch);
        } else {
            let val: f64 = num_buf.parse().ok()?;
            num_buf.clear();
            match ch {
                'D' => total_secs += val * 86_400.0,
                'W' => total_secs += val * 7.0 * 86_400.0,
                _ => return None,
            }
        }
    }

    if let Some(time) = time_part {
        for ch in time.chars() {
            if ch.is_ascii_digit() || ch == '.' {
                num_buf.push(ch);
            } else {
                let val: f64 = num_buf.parse().ok()?;
                num_buf.clear();
                match ch {
                    'H' => total_secs += val * 3600.0,
                    'M' => total_secs += val * 60.0,
                    'S' => total_secs += val,
                    _ => return None,
                }
            }
        }
    }

    Some(total_secs)
}

fn estimate_formats_size(
    formats: Vec<VideoFormat>,
    duration_seconds: f64,
    allow_numeric_format_id_as_bitrate: bool,
) -> Vec<VideoFormat> {
    formats
        .into_iter()
        .map(|mut format| {
            if is_unknown_size(&format.file_size) && duration_seconds > 0.0 {
                let mut bps = parse_bitrate_from_text(&format.bitrate);
                if bps <= 0.0
                    && allow_numeric_format_id_as_bitrate
                    && !format.format_id.is_empty()
                    && format.format_id.bytes().all(|b| b.is_ascii_digit())
                    && let Ok(parsed) = format.format_id.parse::<f64>()
                {
                    bps = parsed;
                }
                if bps > 0.0 {
                    format.file_size = estimate_size_mb(bps, duration_seconds);
                }
            }
            format
        })
        .collect()
}

fn is_unknown_size(size: &str) -> bool {
    size.is_empty() || size == "Unknown"
}

fn parse_bitrate_from_text(bitrate: &str) -> f64 {
    if bitrate.trim().is_empty() {
        return 0.0;
    }

    let Some(regex) = BITRATE_DIGITS_REGEX
        .get_or_init(|| Regex::new(r"(\d+)").ok())
        .as_ref()
    else {
        return 0.0;
    };

    regex
        .captures(bitrate)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<f64>().ok())
        .map_or(0.0, |kbps| kbps * 1000.0)
}

fn estimate_size_mb(bitrate_bps: f64, duration_seconds: f64) -> String {
    let bytes = (bitrate_bps / 8.0) * duration_seconds;
    let mb = bytes / (1024.0 * 1024.0);
    format!("~{mb:.2} MB")
}

fn format_duration_seconds(seconds: f64) -> String {
    let total = seconds.round().max(0.0) as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

fn is_generic_manifest_title(title: &str) -> bool {
    let trimmed = title.trim();
    trimmed.is_empty()
        || contains_ascii_ci(trimmed, b"manifest")
        || contains_ascii_ci(trimmed, b"playlist")
}

fn resolve_channel_from_url(raw_url: &str, current_channel: &str) -> String {
    if (current_channel == "Unknown" || current_channel.trim().is_empty())
        && let Ok(parsed) = Url::parse(raw_url)
        && let Some(host) = parsed.host_str()
    {
        return host.to_owned();
    }
    current_channel.to_owned()
}

fn contains_ascii_ci(haystack: &str, needle: &[u8]) -> bool {
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}
