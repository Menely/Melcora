//! Statistics accounting regressions for the independent Transcoder tool.
use melcora_lib::{AppPaths, PortablePaths, StatisticsData, StatisticsStore, StatsOperationKind};
use std::sync::Arc;

#[test]
fn transcoding_updates_video_totals_without_counting_as_converter()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let paths: Arc<dyn AppPaths> = Arc::new(PortablePaths::from_base_dir(root.path()));
    let statistics = StatisticsStore::load(&paths);
    statistics.record_operation_batch(
        StatsOperationKind::Transcoding,
        2,
        1,
        100,
        &[("Video", 2)],
    )?;
    let snapshot = statistics.snapshot();
    assert_eq!(snapshot.total_transcodes, 2);
    assert_eq!(snapshot.total_conversions, 0);
    assert_eq!(snapshot.total_processed_files, 2);
    assert_eq!(snapshot.total_failed_jobs, 1);
    assert_eq!(snapshot.files_by_category.get("Video"), Some(&2));
    assert_eq!(StatisticsStore::load(&paths).snapshot().total_transcodes, 2);
    Ok(())
}

#[test]
fn older_statistics_default_transcodes_to_zero() -> Result<(), serde_json::Error> {
    let snapshot: StatisticsData = serde_json::from_str(r#"{"TotalConversions":7}"#)?;
    assert_eq!(snapshot.total_conversions, 7);
    assert_eq!(snapshot.total_transcodes, 0);
    Ok(())
}
