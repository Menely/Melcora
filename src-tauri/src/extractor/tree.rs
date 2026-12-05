//! Extractor tree node model with tri-state selection and extraction job builder.

use super::formatter::{
    build_file_caption, format_file_size, format_track_label, get_track_icon_glyph,
    resolve_file_glyph,
};
use crate::{ExtractionFlags, ExtractionJob, MediaStreamInfo};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Extractor tree node: either a root file node or a child track node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractorTreeNode {
    /// Display string shown in the tree.
    pub display_text: String,
    /// Icon glyph for the UI.
    pub icon_glyph: String,
    /// Absolute path to the source media file.
    pub file_path: PathBuf,
    /// Stream index in the container (`-1` for a root file node).
    pub track_index: i32,
    /// Stream type (`video`, `audio`, `subtitle`, `attachment`, or empty for a file node).
    pub track_type: String,
    /// Stream codec (`h264`, `aac`, `subrip`).
    pub codec: String,
    /// Stream language code (`rus`, `eng`).
    pub language: String,
    /// Track title from metadata.
    pub track_title: String,
    /// Formatted file size (for root nodes).
    pub file_size_str: String,
    /// Whether this node represents a root file entry.
    pub is_file_node: bool,
    /// Whether the node is visible after applying global type filters.
    pub is_visible: bool,
    /// Checkbox state: `Some(true)` checked, `Some(false)` unchecked, `None` indeterminate.
    pub check_state: Option<bool>,
    /// Whether the node is expanded in the UI.
    pub is_expanded: bool,
    /// Cached `ffprobe` streams to skip re-probing during extraction.
    pub known_streams: Option<Vec<MediaStreamInfo>>,
    /// Child stream nodes.
    pub children: Vec<ExtractorTreeNode>,
}

impl ExtractorTreeNode {
    /// Creates a root file node with computed caption and formatted size.
    #[must_use]
    pub fn new_file(file_path: impl Into<PathBuf>) -> Self {
        let path = file_path.into();
        let file_size_str = fs::metadata(&path)
            .map(|meta| format_file_size(meta.len()))
            .unwrap_or_default();

        Self {
            display_text: build_file_caption(&path),
            icon_glyph: resolve_file_glyph(&path).to_string(),
            file_path: path,
            track_index: -1,
            track_type: String::new(),
            codec: String::new(),
            language: String::new(),
            track_title: String::new(),
            file_size_str,
            is_file_node: true,
            is_visible: true,
            check_state: Some(false),
            is_expanded: true,
            known_streams: None,
            children: Vec::new(),
        }
    }

    /// Creates a file node populated with child track nodes from an `ffprobe` report.
    #[must_use]
    pub fn from_probed_streams(
        file_path: impl Into<PathBuf>,
        streams: Vec<MediaStreamInfo>,
    ) -> Self {
        let mut root = Self::new_file(file_path);
        root.children = streams
            .iter()
            .map(|stream| Self::from_stream(&root.file_path, stream))
            .collect();
        root.known_streams = Some(streams);
        root.refresh_check_state();
        root
    }

    /// Creates a child stream node from [`MediaStreamInfo`].
    #[must_use]
    pub fn from_stream(file_path: &Path, stream: &MediaStreamInfo) -> Self {
        Self {
            display_text: format_track_label(stream),
            icon_glyph: get_track_icon_glyph(&stream.stream_type).to_string(),
            file_path: file_path.to_path_buf(),
            track_index: stream.index,
            track_type: stream.stream_type.clone(),
            codec: stream.codec.clone(),
            language: stream.language.clone(),
            track_title: stream.title.clone(),
            file_size_str: String::new(),
            is_file_node: false,
            is_visible: true,
            check_state: Some(false),
            is_expanded: false,
            known_streams: None,
            children: Vec::new(),
        }
    }

    /// Toggles selection on the root node and propagates it only to visible children.
    pub fn set_file_checked(&mut self, selected: bool) {
        if !self.is_file_node {
            return;
        }
        for child in &mut self.children {
            if child.is_visible {
                child.check_state = Some(selected);
            }
        }
        self.refresh_check_state();
    }

    /// Toggles selection for a specific stream by `track_index` and recalculates file state.
    pub fn set_track_checked(&mut self, track_index: i32, selected: bool) {
        for child in &mut self.children {
            if child.track_index == track_index {
                child.check_state = Some(selected);
            }
        }
        self.refresh_check_state();
    }

    /// Recalculates the file's tri-state checkbox from its visible streams.
    pub fn refresh_check_state(&mut self) {
        if !self.is_file_node || self.children.is_empty() {
            return;
        }

        let mut visible_count = 0usize;
        let mut selected_count = 0usize;

        for child in &self.children {
            if !child.is_visible {
                continue;
            }
            visible_count += 1;
            if child.check_state == Some(true) {
                selected_count += 1;
            }
        }

        self.check_state = if visible_count == 0 || selected_count == 0 {
            Some(false)
        } else if selected_count == visible_count {
            Some(true)
        } else {
            None
        };
    }

    /// Collects a sorted list of indices for visible checked streams in this file.
    #[must_use]
    pub fn collect_selected_stream_indices(&self) -> Vec<i32> {
        let mut indices: BTreeSet<i32> = BTreeSet::new();
        for child in &self.children {
            if !child.is_file_node
                && child.is_visible
                && child.check_state == Some(true)
                && child.track_index >= 0
            {
                indices.insert(child.track_index);
            }
        }
        indices.into_iter().collect()
    }
}

/// Builds [`ExtractionJob`] entries from the file tree for files with selected streams.
#[must_use]
pub fn build_extraction_jobs(
    files: &[ExtractorTreeNode],
    output_directory: &Path,
    flags: ExtractionFlags,
) -> Vec<ExtractionJob> {
    files
        .iter()
        .filter_map(|file_node| {
            let selected = file_node.collect_selected_stream_indices();
            if selected.is_empty() {
                return None;
            }
            Some(ExtractionJob::create(
                &file_node.file_path,
                output_directory,
                flags,
                Some(selected),
                file_node.known_streams.clone(),
            ))
        })
        .collect()
}
