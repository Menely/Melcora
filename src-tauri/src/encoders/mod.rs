//! Models, trait contract, and external media/document encoders.

pub mod imagemagick;
pub mod libreoffice;
pub mod qaac;

pub use imagemagick::ImageMagickEncoder;
pub use libreoffice::LibreOfficeEncoder;
pub use qaac::QaacEncoder;

use crate::error::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Thread-safe callback for reporting progress.
pub type ProgressCallback<T> = Arc<dyn Fn(T) + Send + Sync>;

/// Encoder category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EncoderCategory {
    /// Audio encoders (FFmpeg, QAAC/ALAC).
    Audio,
    /// Video encoders and container remuxers.
    Video,
    /// Image encoders (ImageMagick).
    Image,
    /// Document converters (LibreOffice).
    Document,
}

/// Single file conversion job unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversionJob {
    /// Unique job identifier.
    pub id: Uuid,
    /// Absolute path to the source file.
    pub input_file_path: PathBuf,
    /// Absolute path to the destination directory.
    pub output_directory: PathBuf,
    /// Target codec or container format (e.g., `"QAAC"`, `"FLAC"`, `"MKV"`).
    pub target_format: String,
    /// Encoding parameters as a key-value map.
    pub encoder_settings: BTreeMap<String, String>,
}

impl ConversionJob {
    /// Creates a new conversion job with an auto-generated identifier.
    #[must_use]
    pub fn create(
        input_file_path: impl Into<PathBuf>,
        output_directory: impl Into<PathBuf>,
        target_format: impl Into<String>,
        encoder_settings: Option<BTreeMap<String, String>>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            input_file_path: input_file_path.into(),
            output_directory: output_directory.into(),
            target_format: target_format.into(),
            encoder_settings: encoder_settings.unwrap_or_default(),
        }
    }
}

/// Intermediate progress report for a conversion job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversionProgress {
    /// Current job identifier.
    pub job_id: Uuid,
    /// Name of the file being processed.
    pub file_name: String,
    /// Completion percentage in `0.0..=100.0`.
    pub percent_complete: f64,
    /// Number of completed jobs in the queue.
    pub completed_jobs: usize,
    /// Total number of jobs in the queue.
    pub total_jobs: usize,
    /// Absolute path to the source file for exact matching with the UI queue row.
    #[serde(default)]
    pub input_file_path: Option<PathBuf>,
    /// Monotonic overall queue progress across parallel workers (`0.0..=100.0`).
    #[serde(default)]
    pub overall_percent: Option<f64>,
}

impl ConversionProgress {
    /// Creates a progress report with the percentage safely clamped to `0.0..=100.0`.
    #[must_use]
    pub fn new(
        job_id: Uuid,
        file_name: impl Into<String>,
        percent_complete: f64,
        completed_jobs: usize,
        total_jobs: usize,
    ) -> Self {
        let clamped_percent = if percent_complete.is_finite() {
            percent_complete.clamp(0.0, 100.0)
        } else {
            0.0
        };

        Self {
            job_id,
            file_name: file_name.into(),
            percent_complete: clamped_percent,
            completed_jobs,
            total_jobs,
            input_file_path: None,
            overall_percent: None,
        }
    }

    /// Attaches the source file path and overall queue percentage.
    #[must_use]
    pub fn with_context(
        mut self,
        input_file_path: impl Into<PathBuf>,
        overall_percent: f64,
    ) -> Self {
        self.input_file_path = Some(input_file_path.into());
        self.overall_percent = Some(if overall_percent.is_finite() {
            overall_percent.clamp(0.0, 100.0)
        } else {
            0.0
        });
        self
    }
}

/// Final result of a single conversion job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ConversionResult {
    /// Job identifier.
    pub job_id: Uuid,
    /// Whether the operation completed successfully.
    pub is_success: bool,
    /// Path to the created output file on success.
    pub output_file_path: Option<PathBuf>,
    /// Error description on failure.
    pub error_message: Option<String>,
    /// Job execution duration.
    pub duration: Duration,
    /// Absolute path to the source file for displaying the result in the UI queue.
    #[serde(default)]
    pub input_file_path: Option<PathBuf>,
}

impl ConversionResult {
    /// Creates a successful conversion result.
    #[must_use]
    pub fn success(job_id: Uuid, output_file_path: impl Into<PathBuf>, duration: Duration) -> Self {
        Self {
            job_id,
            is_success: true,
            output_file_path: Some(output_file_path.into()),
            error_message: None,
            duration,
            input_file_path: None,
        }
    }

    /// Creates a failed conversion result.
    #[must_use]
    pub fn failure(job_id: Uuid, error_message: impl Into<String>, duration: Duration) -> Self {
        Self {
            job_id,
            is_success: false,
            output_file_path: None,
            error_message: Some(error_message.into()),
            duration,
            input_file_path: None,
        }
    }

    /// Attaches the source file path to associate the result with a queue row.
    #[must_use]
    pub fn with_input_path(mut self, input_file_path: impl Into<PathBuf>) -> Self {
        self.input_file_path = Some(input_file_path.into());
        self
    }
}

/// Returns `true` if the job allows overwriting an existing output file.
#[must_use]
pub fn should_overwrite_existing(settings: &BTreeMap<String, String>) -> bool {
    settings
        .get("overwriteExisting")
        .is_some_and(|val| val.eq_ignore_ascii_case("true"))
}

/// Returns the user-configured suffix for the output filename.
#[must_use]
pub fn output_suffix(settings: &BTreeMap<String, String>) -> &str {
    settings
        .get("outputSuffix")
        .map(String::as_str)
        .unwrap_or("")
}

/// Contract for all media and document encoders.
#[async_trait]
pub trait MediaEncoder: Send + Sync {
    /// Encoder category.
    fn category(&self) -> EncoderCategory;

    /// List of target formats supported by this encoder.
    fn supported_formats(&self) -> &[&'static str];

    /// Checks case-insensitively whether the specified target format is supported.
    fn supports(&self, format: &str) -> bool {
        self.supported_formats()
            .iter()
            .any(|item| item.eq_ignore_ascii_case(format))
    }

    /// Asynchronously encodes the conversion job.
    async fn encode(
        &self,
        job: ConversionJob,
        on_progress: ProgressCallback<ConversionProgress>,
        cancellation_token: CancellationToken,
    ) -> Result<ConversionResult>;
}

/// Thread-safe batch progress aggregator shared across multi-job services.
pub(crate) struct BatchProgressTracker {
    state: Mutex<BatchProgressState>,
}

struct BatchProgressState {
    values: Vec<f64>,
    sum: f64,
    completed: usize,
}

impl BatchProgressTracker {
    pub fn new(total_jobs: usize) -> Self {
        Self {
            state: Mutex::new(BatchProgressState {
                values: vec![0.0; total_jobs],
                sum: 0.0,
                completed: 0,
            }),
        }
    }

    pub fn report(
        &self,
        index: usize,
        mut event: ConversionProgress,
        path: &Path,
        completed: bool,
        callback: &ProgressCallback<ConversionProgress>,
    ) {
        let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let state = &mut *guard;
        let percent = event.percent_complete.clamp(0.0, 100.0);
        if let Some(previous) = state.values.get_mut(index) {
            let delta = percent - *previous;
            *previous = percent;
            state.sum += delta;
        }
        if completed {
            state.completed += 1;
        }
        let total = state.values.len().max(1);
        event.completed_jobs = state.completed;
        event.total_jobs = state.values.len();
        event.input_file_path = Some(path.to_path_buf());
        event.overall_percent = Some((state.sum / total as f64).clamp(0.0, 100.0));
        drop(guard);
        callback(event);
    }
}
