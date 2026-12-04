//! Tauri-команды инструмента «Экстрактор»: анализ потоков, фильтрация и извлечение.

use crate::state::AppState;
use crate::{
    ExtractionFlags, ExtractionJob, ExtractionProgress, ExtractionResult, StatsOperationKind,
    TaskbarProgressState,
};
use crate::{ExtractorFilterEngine, ExtractorTreeNode, FilterRuleMap, build_extraction_jobs};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tracing::{error, info};

/// Результат сканирования файла для дерева экстрактора.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbedExtractorFile {
    /// Построенный корневой узел дерева с найденными дорожками.
    pub node: ExtractorTreeNode,
    /// Доступные значения фильтров (`Language`, `Codec`, `Title`) по категориям.
    pub available_options: FilterRuleMap,
}

/// Правило фильтра для применения из интерфейса.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterRuleInput {
    /// Тип потока (`video`, `audio`, `subtitle`, `attachment`).
    pub track_type: String,
    /// Свойство (`Language`, `Codec`, `Title`).
    pub property: String,
    /// Значение правила.
    pub value: String,
}

/// Сканирует медиафайл через `ffprobe` и строит дерево потоков.
#[tauri::command]
pub async fn probe_extractor_file_cmd(
    window: tauri::WebviewWindow,
    operation_id: String,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<ProbedExtractorFile, String> {
    crate::with_tool_log_context("Extractor", async move {
        let path = PathBuf::from(&file_path);
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&file_path)
            .to_owned();
        info!("Анализ потоков файла «{file_name}»");

        let operation = state.operations.try_register_operation(&format!(
            "{}::extractor-probe:{operation_id}",
            window.label()
        ))?;
        let token = operation.token();
        let streams = state
            .stream_extractor
            .inspect_streams(&path, token)
            .await
            .map_err(|err| {
                error!("Ошибка чтения потоков «{file_name}»: {err}");
                err.to_string()
            })?;

        let stream_count = streams.len();
        let node = ExtractorTreeNode::from_probed_streams(path, streams);
        let available_options =
            ExtractorFilterEngine::collect_available_options(std::slice::from_ref(&node));
        info!("Файл «{file_name}» проанализирован (дорожек: {stream_count})");

        Ok(ProbedExtractorFile {
            node,
            available_options,
        })
    })
    .await
}

/// Применяет набор правил фильтрации и флагов видимости к дереву узлов экстрактора.
#[tauri::command]
pub fn apply_extractor_filters_cmd(
    mut nodes: Vec<ExtractorTreeNode>,
    rules: Vec<FilterRuleInput>,
    flags: ExtractionFlags,
    target_category: Option<String>,
) -> Vec<ExtractorTreeNode> {
    let mut engine = ExtractorFilterEngine::new();
    for rule in rules {
        engine.set_rule(&rule.track_type, &rule.property, &rule.value, true);
    }
    let available = ExtractorFilterEngine::collect_available_options(&nodes);
    engine.prune_obsolete_rules(&available);
    engine.apply_to_tree(&mut nodes, flags, target_category.as_deref());
    nodes
}

/// Запускает пакетное извлечение выбранных потоков.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_extraction_cmd(
    app: AppHandle,
    window: tauri::WebviewWindow,
    operation_id: String,
    state: State<'_, AppState>,
    nodes: Vec<ExtractorTreeNode>,
    output_directory: String,
    flags: ExtractionFlags,
    save_alongside_original: Option<bool>,
) -> Result<Vec<ExtractionResult>, String> {
    crate::with_tool_log_context("Extractor", async move {
        let out_dir = PathBuf::from(&output_directory);
        let alongside = save_alongside_original.unwrap_or(false);
        let mut jobs = build_extraction_jobs(&nodes, &out_dir, flags);
        if alongside {
            for job in &mut jobs {
                if let Some(parent) = job.input_file_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    job.output_directory = parent.to_path_buf();
                }
            }
        }
        if jobs.is_empty() {
            return Ok(Vec::new());
        }

        let total_jobs = jobs.len();
        let job_categories = collect_job_categories(&jobs);
        let operation = state
            .operations
            .try_register_operation(&format!("{}::extractor:{operation_id}", window.label()))?;
        let token = operation.token();
        crate::TaskbarProgress::set_progress_state(
            state.taskbar.as_ref(),
            TaskbarProgressState::Normal,
        );

        info!("Старт извлечения потоков (файлов в очереди: {total_jobs})");

        let app_for_progress = app.clone();
        let window_label = window.label().to_owned();
        let taskbar_for_progress = Arc::clone(&state.taskbar);
        let cb: crate::ProgressCallback<ExtractionProgress> = Arc::new(move |report| {
            let overall = ((report.completed_jobs as f64 * 100.0) + report.percent_complete)
                / (total_jobs.max(1) as f64);
            crate::TaskbarProgress::set_progress_percent(
                taskbar_for_progress.as_ref(),
                overall.clamp(0.0, 100.0),
            );
            let _ =
                app_for_progress.emit_to(&window_label, "melcora://extraction-progress", report);
        });

        let res = state.stream_extractor.extract(jobs, Some(cb), token).await;

        drop(operation);
        crate::TaskbarProgress::reset(state.taskbar.as_ref());

        match res {
            Ok(list) => {
                record_extraction_stats(&state, &job_categories, &list);
                Ok(list)
            }
            Err(err) => {
                if !matches!(err, crate::MelcoraError::Cancelled)
                    && let Err(stat_err) = state.statistics.record_operation_batch(
                        StatsOperationKind::Extraction,
                        0,
                        i32::try_from(total_jobs).unwrap_or(1),
                        0,
                        &[],
                    )
                {
                    tracing::warn!(
                        "Не удалось зафиксировать ошибку извлечения в статистике: {stat_err}"
                    );
                }
                error!("Ошибка извлечения потоков: {err}");
                Err(err.to_string())
            }
        }
    })
    .await
}

fn collect_job_categories(jobs: &[ExtractionJob]) -> Vec<(String, &'static str)> {
    jobs.iter()
        .map(|job| {
            let cat = resolve_job_category(job);
            (job.id.to_string(), cat)
        })
        .collect()
}

fn resolve_job_category(job: &ExtractionJob) -> &'static str {
    if let Some(streams) = &job.known_streams {
        let selected_match = |stream_idx: i32| match &job.selected_streams {
            Some(sel) => sel.contains(&stream_idx),
            None => true,
        };
        for stream in streams {
            if !selected_match(stream.index) {
                continue;
            }
            match stream.stream_type.trim().to_ascii_lowercase().as_str() {
                "video" => return "Video",
                "audio" => return "Audio",
                "subtitle" => return "Subtitles",
                _ => {}
            }
        }
    }
    if job.flags.extract_video {
        "Video"
    } else if job.flags.extract_audio {
        "Audio"
    } else if job.flags.extract_subtitles {
        "Subtitles"
    } else {
        "Other"
    }
}

fn record_extraction_stats(
    state: &AppState,
    job_categories: &[(String, &'static str)],
    list: &[ExtractionResult],
) {
    let cat_lookup: HashMap<&str, &'static str> = job_categories
        .iter()
        .map(|(id, cat)| (id.as_str(), *cat))
        .collect();
    let mut success_count = 0i32;
    let mut failed_count = 0i32;
    let mut by_category: HashMap<&'static str, i32> = HashMap::new();

    for item in list {
        if item.is_success {
            success_count = success_count.saturating_add(1);
            let id_key = item.job_id.to_string();
            let cat = cat_lookup.get(id_key.as_str()).copied().unwrap_or("Other");
            let entry = by_category.entry(cat).or_insert(0);
            *entry = entry.saturating_add(1);
        } else {
            failed_count = failed_count.saturating_add(1);
        }
    }

    let pairs: Vec<(&str, i32)> = by_category.into_iter().collect();
    if let Err(err) = state.statistics.record_operation_batch(
        StatsOperationKind::Extraction,
        success_count,
        failed_count,
        0,
        &pairs,
    ) {
        tracing::warn!("Не удалось обновить статистику извлечения потоков: {err}");
    }
}
