//! Application statistics and detailed analytics storage (`statistics.json`),
//! compatible with .NET `TimeSpan.Ticks` format.

use crate::write_atomic;
use crate::{AppPaths, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::warn;

const STATISTICS_FILE_NAME: &str = "statistics.json";

/// Number of .NET 100-nanosecond ticks per second.
const TICKS_PER_SECOND: u128 = 10_000_000;

/// Maximum number of daily entries retained in the activity history.
const MAX_DAILY_ACTIVITY_DAYS: usize = 30;

/// Number of seconds in one UTC day.
const SECONDS_PER_DAY: u64 = 86_400;

/// Batch operation kind for per-module accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsOperationKind {
    /// File conversion in the Converter module.
    Conversion,
    /// Video re-encoding in the Transcoder module.
    Transcoding,
    /// Stream extraction in the Extractor module.
    Extraction,
    /// Media download in the Downloader module.
    Download,
    /// Batch image processing in the Photo Master module.
    PhotoMaster,
    /// AI background removal in the Background Remover module.
    BackgroundRemover,
}

/// Aggregated application activity for a single calendar day.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DailyActivityPoint {
    /// Calendar date in `YYYY-MM-DD` (UTC) format.
    pub date: String,
    /// Number of tool launches on that day.
    pub launches: i32,
    /// Number of successfully processed files on that day.
    pub files: i32,
    /// Time spent in the app on that day (in seconds).
    pub seconds: i64,
    /// Total data processed on that day (in bytes).
    pub bytes: u64,
}

/// Statistics and analytics data serialized to `statistics.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct StatisticsData {
    /// Total number of tool launches.
    pub total_tool_launches: i32,
    /// Total number of processed files.
    pub total_processed_files: i32,
    /// Total time spent in the app (in .NET 100-ns ticks).
    pub total_time_in_app_ticks: i64,
    /// Total number of sessions (app launches).
    pub session_count: i32,
    /// Date of the first recorded launch (`YYYY-MM-DD`).
    pub first_seen_date: Option<String>,
    /// Total volume of processed files in bytes.
    pub total_processed_bytes: u64,
    /// Number of files successfully processed by Converter.
    pub total_conversions: i32,
    /// Number of files successfully re-encoded by Transcoder.
    pub total_transcodes: i32,
    /// Number of files successfully processed by Extractor.
    pub total_extractions: i32,
    /// Number of successful downloads in Downloader.
    pub total_downloads: i32,
    /// Number of images successfully processed by Photo Master.
    pub total_photo_masters: i32,
    /// Number of images successfully processed by Background Remover.
    pub total_bg_removals: i32,
    /// Total number of succeeded jobs.
    pub total_success_jobs: i32,
    /// Total number of failed jobs.
    pub total_failed_jobs: i32,
    /// Launch counts keyed by tool tag (`Converter`, `Extractor`, ...).
    pub tool_launches_by_tag: BTreeMap<String, i32>,
    /// Processed file counts keyed by media category (`Video`, `Audio`, ...).
    pub files_by_category: BTreeMap<String, i32>,
    /// Daily activity history (up to the last 30 days).
    pub daily_activity: Vec<DailyActivityPoint>,
}

impl StatisticsData {
    /// Returns accumulated runtime duration as a [`Duration`].
    #[must_use]
    pub fn total_time(&self) -> Duration {
        if self.total_time_in_app_ticks <= 0 {
            return Duration::ZERO;
        }
        let ticks = self.total_time_in_app_ticks as u128;
        let nanos = ticks.saturating_mul(100);
        let secs = u64::try_from(nanos / 1_000_000_000).unwrap_or(u64::MAX);
        let sub_nanos = u32::try_from(nanos % 1_000_000_000).unwrap_or(0);
        Duration::new(secs, sub_nanos)
    }

    fn ensure_today_entry(&mut self, today: &str) -> &mut DailyActivityPoint {
        if self.first_seen_date.is_none() {
            self.first_seen_date = Some(today.to_owned());
        }
        if let Some(pos) = self
            .daily_activity
            .iter()
            .position(|item| item.date == today)
        {
            return &mut self.daily_activity[pos];
        }
        self.daily_activity.push(DailyActivityPoint {
            date: today.to_owned(),
            ..DailyActivityPoint::default()
        });
        self.daily_activity.sort_by(|a, b| a.date.cmp(&b.date));
        if self.daily_activity.len() > MAX_DAILY_ACTIVITY_DAYS {
            let overflow = self.daily_activity.len() - MAX_DAILY_ACTIVITY_DAYS;
            self.daily_activity.drain(..overflow);
        }
        let idx = self
            .daily_activity
            .iter()
            .position(|item| item.date == today)
            .unwrap_or_else(|| self.daily_activity.len().saturating_sub(1));
        &mut self.daily_activity[idx]
    }
}

/// Thread-safe manager for application usage statistics and analytics.
pub struct StatisticsStore {
    file_path: PathBuf,
    data: Mutex<StatisticsData>,
    persistence: Mutex<()>,
}

impl std::fmt::Debug for StatisticsStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatisticsStore")
            .field("file_path", &self.file_path)
            .finish_non_exhaustive()
    }
}

impl StatisticsStore {
    /// Loads statistics from the application data directory.
    #[must_use]
    pub fn load(app_paths: &Arc<dyn AppPaths>) -> Self {
        let file_path = app_paths.data_directory().join(STATISTICS_FILE_NAME);
        let initial = load_statistics(&file_path);

        Self {
            file_path,
            data: Mutex::new(initial),
            persistence: Mutex::new(()),
        }
    }

    /// Returns a snapshot of current counters and analytics series.
    #[must_use]
    pub fn snapshot(&self) -> StatisticsData {
        self.data
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Records a new session on application startup and persists to disk.
    pub fn register_session(&self) -> Result<()> {
        let today = current_utc_date_iso();
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = self.update_and_clone(|data| {
            data.session_count = data.session_count.saturating_add(1);
            let _ = data.ensure_today_entry(&today);
        });
        save_statistics(&self.file_path, &snapshot)
    }

    /// Increments the tool launch counter by 1 (without a specific tag).
    pub fn register_tool_launch(&self) -> Result<()> {
        self.register_tool_launch_for(None)
    }

    /// Records a tool launch (and increments the per-tool counter if `tag` is provided).
    pub fn register_tool_launch_for(&self, tag: Option<&str>) -> Result<()> {
        let today = current_utc_date_iso();
        let clean_tag = tag.map(str::trim).filter(|value| !value.is_empty());
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = self.update_and_clone(|data| {
            data.total_tool_launches = data.total_tool_launches.saturating_add(1);
            if let Some(tool_tag) = clean_tag {
                let entry = data
                    .tool_launches_by_tag
                    .entry(tool_tag.to_owned())
                    .or_insert(0);
                *entry = entry.saturating_add(1);
            }
            let day = data.ensure_today_entry(&today);
            day.launches = day.launches.saturating_add(1);
        });
        save_statistics(&self.file_path, &snapshot)
    }

    /// Increments the processed files counter (if `count > 0`) and persists to disk.
    pub fn add_processed_files(&self, count: i32) -> Result<()> {
        if count <= 0 {
            return Ok(());
        }
        let today = current_utc_date_iso();
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = self.update_and_clone(|data| {
            data.total_processed_files = data.total_processed_files.saturating_add(count);
            data.total_success_jobs = data.total_success_jobs.saturating_add(count);
            let day = data.ensure_today_entry(&today);
            day.files = day.files.saturating_add(count);
        });
        save_statistics(&self.file_path, &snapshot)
    }

    /// Records the outcome of an operation batch (successes, failures, byte count, and category counts).
    pub fn record_operation_batch(
        &self,
        kind: StatsOperationKind,
        success_count: i32,
        failed_count: i32,
        processed_bytes: u64,
        category_counts: &[(&str, i32)],
    ) -> Result<()> {
        if success_count <= 0 && failed_count <= 0 && processed_bytes == 0 {
            return Ok(());
        }
        let today = current_utc_date_iso();
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = self.update_and_clone(|data| {
            if success_count > 0 {
                data.total_processed_files =
                    data.total_processed_files.saturating_add(success_count);
                data.total_success_jobs = data.total_success_jobs.saturating_add(success_count);
                match kind {
                    StatsOperationKind::Transcoding => {
                        data.total_transcodes = data.total_transcodes.saturating_add(success_count);
                    }
                    StatsOperationKind::Conversion => {
                        data.total_conversions =
                            data.total_conversions.saturating_add(success_count);
                    }
                    StatsOperationKind::Extraction => {
                        data.total_extractions =
                            data.total_extractions.saturating_add(success_count);
                    }
                    StatsOperationKind::Download => {
                        data.total_downloads = data.total_downloads.saturating_add(success_count);
                    }
                    StatsOperationKind::PhotoMaster => {
                        data.total_photo_masters =
                            data.total_photo_masters.saturating_add(success_count);
                    }
                    StatsOperationKind::BackgroundRemover => {
                        data.total_bg_removals =
                            data.total_bg_removals.saturating_add(success_count);
                    }
                }
            }
            if failed_count > 0 {
                data.total_failed_jobs = data.total_failed_jobs.saturating_add(failed_count);
            }
            data.total_processed_bytes = data.total_processed_bytes.saturating_add(processed_bytes);

            for &(category, count) in category_counts {
                if count <= 0 {
                    continue;
                }
                let entry = data
                    .files_by_category
                    .entry(category.to_owned())
                    .or_insert(0);
                *entry = entry.saturating_add(count);
            }

            let day = data.ensure_today_entry(&today);
            if success_count > 0 {
                day.files = day.files.saturating_add(success_count);
            }
            day.bytes = day.bytes.saturating_add(processed_bytes);
        });
        save_statistics(&self.file_path, &snapshot)
    }

    /// Adds elapsed runtime in the application to statistics and persists to disk.
    pub fn add_time_in_app(&self, elapsed: Duration) -> Result<()> {
        if elapsed.is_zero() {
            return Ok(());
        }
        let delta_ticks_u128 = (elapsed.as_nanos() / 100).max(
            u128::from(elapsed.as_secs()).saturating_mul(TICKS_PER_SECOND)
                + u128::from(elapsed.subsec_nanos() / 100),
        );
        let delta_ticks = i64::try_from(delta_ticks_u128).unwrap_or(i64::MAX);
        let delta_secs = i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX);
        let today = current_utc_date_iso();

        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = self.update_and_clone(|data| {
            data.total_time_in_app_ticks = data.total_time_in_app_ticks.saturating_add(delta_ticks);
            if delta_secs > 0 {
                let day = data.ensure_today_entry(&today);
                day.seconds = day.seconds.saturating_add(delta_secs);
            }
        });
        save_statistics(&self.file_path, &snapshot)
    }

    /// Resets accumulated statistics while preserving the current session.
    pub fn reset(&self) -> Result<StatisticsData> {
        let today = current_utc_date_iso();
        let _persistence = self.persistence.lock().unwrap_or_else(|p| p.into_inner());
        let mut snapshot = StatisticsData {
            session_count: 1,
            first_seen_date: Some(today.clone()),
            ..StatisticsData::default()
        };
        let _ = snapshot.ensure_today_entry(&today);
        // Publish the reset only after durable storage succeeds. Other writers
        // share the persistence lock, so a failed reset keeps the live counters.
        save_statistics(&self.file_path, &snapshot)?;
        *self.data.lock().unwrap_or_else(|p| p.into_inner()) = snapshot.clone();
        Ok(snapshot)
    }

    fn update_and_clone(&self, mutator: impl FnOnce(&mut StatisticsData)) -> StatisticsData {
        let mut guard = self.data.lock().unwrap_or_else(|p| p.into_inner());
        mutator(&mut guard);
        guard.clone()
    }
}

/// Returns the current UTC date formatted as `YYYY-MM-DD`.
#[must_use]
pub fn current_utc_date_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur| dur.as_secs());
    let days = i64::try_from(secs / SECONDS_PER_DAY).unwrap_or(0);
    days_to_iso_date(days)
}

/// Converts days since the Unix epoch (`1970-01-01`) into a `YYYY-MM-DD` string.
#[must_use]
pub fn days_to_iso_date(days_since_epoch: i64) -> String {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

fn load_statistics(file_path: &Path) -> StatisticsData {
    if !file_path.is_file() {
        return StatisticsData::default();
    }

    match fs::read_to_string(file_path)
        .ok()
        .and_then(|json| serde_json::from_str::<StatisticsData>(&json).ok())
    {
        Some(loaded) => loaded,
        None => {
            warn!(
                path = %file_path.display(),
                "Failed to read statistics file; counters were reset"
            );
            StatisticsData::default()
        }
    }
}

fn save_statistics(file_path: &Path, data: &StatisticsData) -> Result<()> {
    let json =
        serde_json::to_string_pretty(data).map_err(|err| crate::MelcoraError::ParseError {
            context: "statistics.json".to_owned(),
            message: err.to_string(),
        })?;
    write_atomic(file_path, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_to_iso_date_handles_epoch_and_leap_years() {
        assert_eq!(days_to_iso_date(0), "1970-01-01");
        assert_eq!(days_to_iso_date(19_723), "2024-01-01");
        assert_eq!(days_to_iso_date(19_782), "2024-02-29");
    }

    #[test]
    fn failed_reset_preserves_current_statistics() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let blocked_parent = directory.path().join("not-a-directory");
        fs::write(&blocked_parent, b"blocked")?;
        let initial = StatisticsData {
            total_processed_files: 7,
            session_count: 3,
            ..StatisticsData::default()
        };
        let store = StatisticsStore {
            file_path: blocked_parent.join(STATISTICS_FILE_NAME),
            data: Mutex::new(initial.clone()),
            persistence: Mutex::new(()),
        };
        assert!(store.reset().is_err());
        assert_eq!(store.snapshot(), initial);
        Ok(())
    }

    #[test]
    fn successful_reset_publishes_persisted_snapshot() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = StatisticsStore {
            file_path: directory.path().join(STATISTICS_FILE_NAME),
            data: Mutex::new(StatisticsData {
                total_processed_files: 7,
                ..StatisticsData::default()
            }),
            persistence: Mutex::new(()),
        };
        let saved = store.reset()?;
        assert_eq!(saved.total_processed_files, 0);
        assert_eq!(saved.session_count, 1);
        assert_eq!(store.snapshot(), saved);
        assert_eq!(load_statistics(&store.file_path), saved);
        Ok(())
    }
}
