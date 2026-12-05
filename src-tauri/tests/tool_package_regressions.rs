//! Регрессия приоритетного поиска переименованных бинарников.
use melcora_lib::{PortableToolLocator, ToolLocator, exe_file_name};
#[test]
fn locator_prefers_m_ffmpeg_and_m_ffprobe() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let dir = root.path().join("tools").join("ffmpeg");
    std::fs::create_dir_all(&dir)?;
    for name in [
        "ffmpeg",
        "a-ffmpeg",
        "m-ffmpeg",
        "ffprobe",
        "a-ffprobe",
        "m-ffprobe",
    ] {
        let file = dir.join(exe_file_name(name));
        std::fs::write(&file, b"binary")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    let locator = PortableToolLocator::from_base_dir(root.path());
    assert_eq!(locator.ffmpeg_path()?, dir.join(exe_file_name("m-ffmpeg")));
    assert_eq!(
        locator.ffprobe_path()?,
        dir.join(exe_file_name("m-ffprobe"))
    );
    Ok(())
}
#[test]
fn locator_discovers_specialized_tools_in_separate_folders()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    for (directory, binary) in [
        ("mkvmerge", "mkvextract"),
        ("mkvmerge", "mkvpropedit"),
        ("qpdf", "qpdf"),
        ("exiftool", "exiftool"),
    ] {
        let folder = root.path().join("tools").join(directory);
        std::fs::create_dir_all(&folder)?;
        let file = folder.join(exe_file_name(binary));
        std::fs::write(&file, b"binary")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    let locator = PortableToolLocator::from_base_dir(root.path());
    assert_eq!(
        locator.mkvextract_path()?,
        root.path()
            .join("tools")
            .join("mkvmerge")
            .join(exe_file_name("mkvextract"))
    );
    assert_eq!(
        locator.mkvpropedit_path()?,
        root.path()
            .join("tools")
            .join("mkvmerge")
            .join(exe_file_name("mkvpropedit"))
    );
    assert_eq!(
        locator.qpdf_path()?,
        root.path()
            .join("tools")
            .join("qpdf")
            .join(exe_file_name("qpdf"))
    );
    assert_eq!(
        locator.exiftool_path()?,
        root.path()
            .join("tools")
            .join("exiftool")
            .join(exe_file_name("exiftool"))
    );
    Ok(())
}
#[test]
fn locator_discovers_qpdf_bin_layout() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let directory = root.path().join("tools").join("qpdf").join("bin");
    std::fs::create_dir_all(&directory)?;
    let file = directory.join(exe_file_name("qpdf"));
    std::fs::write(&file, b"binary")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
    }
    assert_eq!(
        PortableToolLocator::from_base_dir(root.path()).qpdf_path()?,
        file
    );
    Ok(())
}
#[test]
fn stale_install_cancel_does_not_cancel_next_run() -> Result<(), Box<dyn std::error::Error>> {
    let registry = melcora_lib::operations::OperationRegistry::default();
    let first_id = uuid::Uuid::new_v4();
    let second_id = uuid::Uuid::new_v4();
    let first = registry.reserve_tool_install("main", first_id)?;
    assert!(
        registry
            .try_register_operation("main::converter:busy")
            .is_err()
    );
    drop(first);
    let second = registry.reserve_tool_install("main", second_id)?;
    assert!(!registry.cancel_operation(&format!("__tool_install__:main:{first_id}")));
    assert!(!second.token().is_cancelled());
    assert!(!registry.cancel_operation(&format!("__tool_install__:other:{second_id}")));
    assert!(registry.cancel_operation(&format!("__tool_install__:main:{second_id}")));
    assert!(second.token().is_cancelled());
    drop(second);
    assert!(
        registry
            .try_register_operation("main::converter:ready")
            .is_ok()
    );
    Ok(())
}
