//! Tests for external process environments and temporary directory ownership.
use melcora_lib::{ProcessRequest, ProcessRunner, SystemProcessRunner};
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn process_uses_portable_temp_and_cleans_workspace() -> Result<(), Box<dyn std::error::Error>>
{
    let root = tempfile::TempDir::new()?;
    let before = std::env::temp_dir();
    let runner = SystemProcessRunner::with_temp_directory(root.path().to_path_buf());
    #[cfg(windows)]
    let request = {
        let system = std::env::var_os("SystemRoot").ok_or("SystemRoot is not set")?;
        ProcessRequest::new(std::path::PathBuf::from(system).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe"),vec!["-NoProfile".to_owned(),"-NonInteractive".to_owned(),"-Command".to_owned(),"[Console]::WriteLine($env:TEMP); [Console]::WriteLine([Environment]::CurrentDirectory)".to_owned()])
    };
    #[cfg(unix)]
    let request = ProcessRequest::new(
        "/bin/sh",
        vec![
            "-c".to_owned(),
            "printf '%s\\n' \"$TMPDIR\"; pwd".to_owned(),
        ],
    );
    let result = runner.run(request, CancellationToken::new(), None).await?;
    assert!(result.is_success());
    let lines: Vec<_> = result.standard_output.lines().collect();
    assert_eq!(lines.len(), 2);
    let workspace = std::path::PathBuf::from(lines[0]);
    let current_dir = std::path::PathBuf::from(lines[1]);
    assert!(workspace.starts_with(root.path().join("process")));
    // On Windows, Win32 `GetTempPath` may contain an 8.3 short name (`USER~1`), whereas `CurrentDirectory` has the full name;
    // verify that the unique working subdirectory `<temp_root>/process/<uuid>` matches.
    assert_eq!(current_dir.file_name(), workspace.file_name());
    assert_eq!(
        current_dir.parent().and_then(|p| p.file_name()),
        workspace.parent().and_then(|p| p.file_name())
    );
    assert_eq!(
        current_dir
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name()),
        root.path().file_name()
    );
    assert!(!workspace.exists());
    assert_eq!(std::env::temp_dir(), before);
    assert!(root.path().join("cache").join("deno").is_dir());
    Ok(())
}
#[test]
fn locator_caches_only_absolute_paths() -> Result<(), Box<dyn std::error::Error>> {
    use melcora_lib::{PortableToolLocator, ToolLocator, exe_file_name};
    let root = tempfile::TempDir::new_in(".")?;
    let directory = root.path().join("tools").join("ffmpeg");
    std::fs::create_dir_all(&directory)?;
    let binary = directory.join(exe_file_name("ffmpeg"));
    std::fs::write(&binary, b"test")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755))?;
    }
    let locator = PortableToolLocator::from_base_dir(root.path());
    assert!(locator.ffmpeg_path()?.is_absolute());
    assert!(locator.ffmpeg_path()?.is_absolute());
    Ok(())
}
