//! Centralized registry of all Melcora tools and categories
//! (8 working sections + 8 upcoming placeholder tool pages).

use serde::{Deserialize, Serialize};

/// Description of a single tool or utility tab for navigation and the home showcase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDefinition {
    /// Unique string route tag (compatible with C# `ToolRegistry`).
    pub tag: &'static str,
    /// Display title.
    pub title: &'static str,
    /// Short purpose description for the home showcase.
    pub description: &'static str,
    /// Category identifier (`General`, `Video`, `Audio`, `Metadata`, `Images`, `Documents`, `System`).
    pub category: &'static str,
    /// Whether the tool tab can be closed (`false` for the home page).
    pub is_closable: bool,
    /// Whether the tool implementation is currently available (`false` for the 8 placeholders).
    pub is_available: bool,
}

/// Description of a tool category for the home page showcase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCategoryInfo {
    /// Category identifier.
    pub tag: &'static str,
    /// Category display title.
    pub title: &'static str,
    /// Tools in this category.
    pub tools: Vec<ToolDefinition>,
}

const ALL_TOOLS: &[ToolDefinition] = &[
    ToolDefinition {
        tag: "Home",
        title: "Home",
        description: "Overview of all tools and usage statistics",
        category: "System",
        is_closable: false,
        is_available: true,
    },
    ToolDefinition {
        tag: "Converter",
        title: "Converter",
        description: "Video remuxing, audio encoding, image and document conversion",
        category: "General",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Extractor",
        title: "Extractor",
        description: "Extract individual video/audio tracks, subtitles, and fonts",
        category: "General",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Downloader",
        title: "Downloader",
        description: "Download videos and playlists by URL",
        category: "General",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Transcoder",
        title: "Transcoder",
        description: "Re-encode video with custom codec and quality settings",
        category: "Video",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Muxing",
        title: "Muxing",
        description: "Combine video and audio tracks into one file without re-encoding",
        category: "Video",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "Downmix",
        title: "Downmix",
        description: "Mix multi-channel surround audio down to stereo",
        category: "Audio",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "AudioTrim",
        title: "Audio Trim",
        description: "Cut audio segments by timestamps or silence boundaries",
        category: "Audio",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "MetadataEditor",
        title: "Metadata Editor",
        description: "View and edit tags, titles, and cover art",
        category: "Metadata",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "MetadataClear",
        title: "Metadata Stripper",
        description: "Completely remove tags and embedded metadata from files",
        category: "Metadata",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "PhotoMaster",
        title: "Photo Master",
        description: "Batch black-bar trimming, resizing, and target-size image compression",
        category: "Images",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "BackgroundRemover",
        title: "Background Remover",
        description: "AI background removal using rembg with downloadable ONNX models",
        category: "Images",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "PdfMaster",
        title: "PDF Master",
        description: "Merge, split, and reorder document pages",
        category: "Documents",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "Analytics",
        title: "Analytics",
        description: "Detailed usage statistics, activity charts, and tool rankings",
        category: "System",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Settings",
        title: "Settings",
        description: "Window appearance, app branding, temporary files, and presets",
        category: "System",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "GlobalLogs",
        title: "Global Logs",
        description: "Real-time application event log and external tool output",
        category: "System",
        is_closable: true,
        is_available: true,
    },
];

/// Returns the full list of registered tools and tabs.
#[must_use]
pub const fn all_tools() -> &'static [ToolDefinition] {
    ALL_TOOLS
}

/// Finds a tool definition by its unique string tag (case-insensitive).
#[must_use]
pub fn find_tool_by_tag(tag: &str) -> Option<&'static ToolDefinition> {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return None;
    }
    ALL_TOOLS
        .iter()
        .find(|item| item.tag.eq_ignore_ascii_case(trimmed))
}

/// Builds the home page showcase categories in their canonical section order.
#[must_use]
pub fn home_categories() -> Vec<ToolCategoryInfo> {
    const CATEGORY_META: [(&str, &str); 6] = [
        ("General", "General"),
        ("Video", "Video"),
        ("Audio", "Audio"),
        ("Metadata", "Metadata"),
        ("Images", "Images"),
        ("Documents", "Documents"),
    ];

    CATEGORY_META
        .iter()
        .map(|&(tag, title)| ToolCategoryInfo {
            tag,
            title,
            tools: ALL_TOOLS
                .iter()
                .filter(|tool| tool.category == tag)
                .cloned()
                .collect(),
        })
        .collect()
}

/// Resolves the logical log source (tool tag) from a `tracing` event `target`.
/// Used as a fallback when an operation is not wrapped in an explicit `with_tool_log_context`.
#[must_use]
pub fn resolve_log_source_from_target(target: &str) -> &'static str {
    const TARGET_ROUTES: &[(&str, &str)] = &[
        ("ffmpeg::extract", "Extractor"),
        ("converter", "Converter"),
        ("extractor", "Extractor"),
        ("downloader", "Downloader"),
        ("mediainfo", "MediaInfo"),
        ("media_info", "MediaInfo"),
        ("transcoder", "Transcoder"),
        ("muxing", "Muxing"),
        ("downmix", "Downmix"),
        ("audio_trim", "AudioTrim"),
        ("audiotrim", "AudioTrim"),
        ("metadata_editor", "MetadataEditor"),
        ("metadataeditor", "MetadataEditor"),
        ("metadata_clear", "MetadataClear"),
        ("metadataclear", "MetadataClear"),
        ("photo_master", "PhotoMaster"),
        ("photomaster", "PhotoMaster"),
        ("background_remover", "BackgroundRemover"),
        ("backgroundremover", "BackgroundRemover"),
        ("pdf_master", "PdfMaster"),
        ("pdfmaster", "PdfMaster"),
    ];

    let normalized = target.to_ascii_lowercase();
    for &(segment, source) in TARGET_ROUTES {
        if normalized.contains(segment) {
            return source;
        }
    }
    "System"
}
