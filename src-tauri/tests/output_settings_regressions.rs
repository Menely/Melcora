//! Tests for output preservation and concurrent settings updates.
use melcora_lib::portable::output_path::OutputReservation;
use melcora_lib::{AppPaths, PortablePaths, SettingsStore};
use std::{fs, sync::Arc};

#[test]
fn reservations_keep_distinct_results_and_refuse_external_overwrite()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::TempDir::new()?;
    let target = dir.path().join("movie.flac");
    let first = OutputReservation::acquire(target.clone(), false)?;
    let second = OutputReservation::acquire(target.clone(), false)?;
    assert_ne!(first.path(), second.path());
    let one = dir.path().join("one.tmp");
    let two = dir.path().join("two.tmp");
    fs::write(&one, b"first")?;
    fs::write(&two, b"second")?;
    first.commit(&one)?;
    second.commit(&two)?;
    assert_eq!(fs::read(first.path())?, b"first");
    assert_eq!(fs::read(second.path())?, b"second");
    let third = OutputReservation::acquire(dir.path().join("external.bin"), false)?;
    fs::write(third.path(), b"external")?;
    let other = dir.path().join("other.tmp");
    fs::write(&other, b"replacement")?;
    assert!(third.commit(&other).is_err());
    assert_eq!(fs::read(third.path())?, b"external");
    Ok(())
}

#[test]
fn settings_merge_preserves_disjoint_changes_and_rejects_conflict()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::TempDir::new()?;
    let paths: Arc<dyn AppPaths> = Arc::new(PortablePaths::from_base_dir(dir.path()));
    let store = SettingsStore::load(&paths);
    let base = store.snapshot();
    let mut first = base.clone();
    first.app_name = "First window".to_owned();
    store.merge_snapshot(&base, &first)?;
    let mut second = base.clone();
    second.remember_window_size = !base.remember_window_size;
    let merged = store.merge_snapshot(&base, &second)?;
    assert_eq!(merged.app_name, first.app_name);
    assert_eq!(merged.remember_window_size, second.remember_window_size);
    second.app_name = "Second window".to_owned();
    assert!(store.merge_snapshot(&base, &second).is_err());
    assert_eq!(SettingsStore::load(&paths).snapshot(), merged);
    Ok(())
}
#[test]
fn publication_supports_long_destination_paths() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::TempDir::new()?;
    let mut directory = root.path().to_path_buf();
    for _ in 0..6 {
        directory = directory.join("x".repeat(55));
    }
    fs::create_dir_all(&directory)?;
    let source = directory.join("source.tmp");
    fs::write(&source, b"complete")?;
    let result = OutputReservation::acquire(directory.join("result.bin"), false)?;
    result.commit(&source)?;
    assert_eq!(fs::read(result.path())?, b"complete");
    Ok(())
}
