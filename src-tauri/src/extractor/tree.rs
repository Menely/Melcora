//! Модель узла дерева экстрактора с трёхсостоянийным выбором и построитель заданий.

use super::formatter::{
    build_file_caption, format_file_size, format_track_label, get_track_icon_glyph,
    resolve_file_glyph,
};
use crate::{ExtractionFlags, ExtractionJob, MediaStreamInfo};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Узел дерева экстрактора: файл (корень) или отдельная дорожка (дочерний узел).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtractorTreeNode {
    /// Отображаемая строка в дереве.
    pub display_text: String,
    /// Глиф иконки для интерфейса.
    pub icon_glyph: String,
    /// Абсолютный путь к исходному медиафайлу.
    pub file_path: PathBuf,
    /// Индекс потока в контейнере (`-1` для корневого узла файла).
    pub track_index: i32,
    /// Тип потока (`video`, `audio`, `subtitle`, `attachment` или пусто для файла).
    pub track_type: String,
    /// Кодек потока (`h264`, `aac`, `subrip`).
    pub codec: String,
    /// Код языка потока (`rus`, `eng`).
    pub language: String,
    /// Название дорожки из метаданных.
    pub track_title: String,
    /// Отформатированный размер файла (для корневых узлов).
    pub file_size_str: String,
    /// Признак корневого файлового узла.
    pub is_file_node: bool,
    /// Видим ли узел в дереве после применения глобальных фильтров типов.
    pub is_visible: bool,
    /// Состояние чекбокса: `Some(true)` — выбран, `Some(false)` — снят, `None` — частичный выбор.
    pub check_state: Option<bool>,
    /// Развёрнут ли узел в UI.
    pub is_expanded: bool,
    /// Кэшированные потоки `ffprobe` для пропуска повторного анализа при извлечении.
    pub known_streams: Option<Vec<MediaStreamInfo>>,
    /// Дочерние узлы потоков.
    pub children: Vec<ExtractorTreeNode>,
}

impl ExtractorTreeNode {
    /// Создаёт корневой файловый узел с вычисленной подписью и размером.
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

    /// Создаёт файловый узел сразу с готовыми дочерними узлами из отчёта `ffprobe`.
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

    /// Создаёт дочерний узел потока из [`MediaStreamInfo`].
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

    /// Изменяет выбор корневого узла и распространяет его только на видимых детей.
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

    /// Изменяет выбор конкретного потока по `track_index` и пересчитывает состояние файла.
    pub fn set_track_checked(&mut self, track_index: i32, selected: bool) {
        for child in &mut self.children {
            if child.track_index == track_index {
                child.check_state = Some(selected);
            }
        }
        self.refresh_check_state();
    }

    /// Пересчитывает трёхсостоянийный чекбокс файла на основе видимых потоков.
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

    /// Собирает отсортированный список индексов видимых выбранных потоков файла.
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

/// Строит список [`ExtractionJob`] из дерева файлов только для файлов с выбранными потоками.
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
