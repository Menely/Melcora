//! Tauri commands for the Extractor tool: stream inspection, filtering, and extraction.

use crate::commands::{TaskbarRunGuard, emit_window_progress, parse_operation_uuid};
use crate::state::AppState;
use crate::{
    ExtractionFlags, ExtractionJob, ExtractionProgress, ExtractionResult, StatsOperationKind,
};
use crate::{ExtractorFilterEngine, ExtractorTreeNode, FilterRuleMap, build_extraction_jobs};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use tracing::{error, info};

/// Result of scanning a file for the extractor stream tree.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbedExtractorFile {
    /// Constructed root tree node containing discovered tracks.
    pub node: ExtractorTreeNode,
    /// Available filter values (`Language`, `Codec`, `Title`) grouped by category.
    pub available_options: FilterRuleMap,
}

/// Filter rule supplied from the UI.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterRuleInput {
    /// Stream type (`video`, `audio`, `subtitle`, `attachment`).
    pub track_type: String,
    /// Property (`Language`, `Codec`, `Title`).
    pub property: String,
    /// Rule value.
    pub value: String,
}

/// Probes a media file using `ffprobe` and builds its stream tree.
#[tauri::command]
pub async fn probe_extractor_file_cmd(
    window: tauri::WebviewWindow,
    operation_id: String,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<ProbedExtractorFile, String> {
    parse_operation_uuid(&operation_id, "extractor probe")?;
    crate::with_tool_log_context("Extractor", async move {
        let path = PathBuf::from(&file_path);
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&file_path)
            .to_owned();
        info!("Inspecting streams for \"{file_name}\"");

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
                error!("Failed to read streams for \"{file_name}\": {err}");
                err.to_string()
            })?;

        let stream_count = streams.len();
        let node = ExtractorTreeNode::from_probed_streams(path, streams);
        let available_options =
            ExtractorFilterEngine::collect_available_options(std::slice::from_ref(&node));
        info!("Analyzed \"{file_name}\" (tracks: {stream_count})");

        Ok(ProbedExtractorFile {
            node,
            available_options,
        })
    })
    .await
}

/// Applies filter rules and visibility flags to the extractor node tree.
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

/// Starts batch extraction of the selected streams.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_extraction_cmd(
    window: tauri::WebviewWindow,
    operation_id: String,
    state: State<'_, AppState>,
    nodes: Vec<ExtractorTreeNode>,
    output_directory: String,
    flags: ExtractionFlags,
    save_alongside_original: Option<bool>,
) -> Result<Vec<ExtractionResult>, String> {
    parse_operation_uuid(&operation_id, "extractor")?;
    crate::with_tool_log_context("Extractor", async move {
        let out_dir = PathBuf::from(&output_directory);
        let jobs = prepare_extraction_jobs(
            &nodes,
            &out_dir,
            flags,
            save_alongside_original.unwrap_or(false),
        );
        if jobs.is_empty() {
            return Ok(Vec::new());
        }

        let total_jobs = jobs.len();
        let job_categories = collect_job_categories(&jobs);
        let operation = state
            .operations
            .try_register_operation(&format!("{}::extractor:{operation_id}", window.label()))?;
        let taskbar_guard = Arc::new(TaskbarRunGuard::start(state.taskbar.clone()));

        info!(
            alongside = save_alongside_original.unwrap_or(false),
            output_dir = %out_dir.display(),
            "Starting stream extraction (queued files: {total_jobs})"
        );

        let cb = build_extraction_progress_cb(
            window,
            Arc::clone(&taskbar_guard),
            operation_id,
            total_jobs,
        );
        let res = crate::with_pause_controller(
            operation.pause(),
            state
                .stream_extractor
                .extract(jobs, Some(cb), operation.token()),
        )
        .await;

        drop(taskbar_guard);
        drop(operation);

        handle_extraction_result(&state, &job_categories, total_jobs, res)
    })
    .await
}

fn prepare_extraction_jobs(
    nodes: &[ExtractorTreeNode],
    out_dir: &std::path::Path,
    flags: ExtractionFlags,
    alongside: bool,
) -> Vec<ExtractionJob> {
    let mut jobs = build_extraction_jobs(nodes, out_dir, flags);
    if alongside {
        for job in &mut jobs {
            if let Some(parent) = job.input_file_path.parent()
                && !parent.as_os_str().is_empty()
            {
                job.output_directory = parent.to_path_buf();
            }
        }
    }
    jobs
}

fn build_extraction_progress_cb(
    window: tauri::WebviewWindow,
    taskbar: Arc<TaskbarRunGuard>,
    operation_id: String,
    total_jobs: usize,
) -> crate::ProgressCallback<ExtractionProgress> {
    Arc::new(move |report| {
        let overall = ((report.completed_jobs as f64 * 100.0) + report.percent_complete)
            / (total_jobs.max(1) as f64);
        taskbar.update(overall);
        emit_window_progress(
            &window,
            "melcora://extraction-progress",
            &operation_id,
            report,
        );
    })
}

fn handle_extraction_result(
    state: &AppState,
    job_categories: &[(String, &'static str)],
    total_jobs: usize,
    res: crate::Result<Vec<ExtractionResult>>,
) -> Result<Vec<ExtractionResult>, String> {
    match res {
        Ok(list) => {
            record_extraction_stats(state, job_categories, &list);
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
                tracing::warn!("Failed to record extraction failure in statistics: {stat_err}");
            }
            error!("Stream extraction failed: {err}");
            Err(err.to_string())
        }
    }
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
        tracing::warn!("Failed to update stream extraction statistics: {err}");
    }
}
