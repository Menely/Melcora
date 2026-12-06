//! Regressions for process lifecycle and credential protection.

use melcora_lib::auth::{AuthStore, crypto};
use melcora_lib::write_netrc;
use std::fs;
use tempfile::TempDir;

#[tokio::test]
async fn system_runner_preserves_large_structured_stdout() -> Result<(), Box<dyn std::error::Error>>
{
    use melcora_lib::{ProcessRequest, ProcessRunner, SystemProcessRunner};
    use tokio_util::sync::CancellationToken;
    #[cfg(windows)]
    let request = {
        let system = std::env::var_os("SystemRoot").ok_or("SystemRoot is not set")?;
        let executable = std::path::PathBuf::from(system)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        ProcessRequest::new(
            executable,
            vec![
                "-NoProfile".to_owned(),
                "-NonInteractive".to_owned(),
                "-Command".to_owned(),
                "[Console]::Write('{\"padding\":\"' + ('x' * 300000) + '\"}')".to_owned(),
            ],
        )
    };
    #[cfg(unix)]
    let request = ProcessRequest::new(
        "/bin/sh",
        vec![
            "-c".to_owned(),
            "printf '{\"padding\":\"'; head -c 300000 /dev/zero | tr '\\000' x; printf '\"}'"
                .to_owned(),
        ],
    );
    let output = SystemProcessRunner::new()
        .run_structured(request, CancellationToken::new())
        .await?;
    assert!(output.is_success());
    assert!(!output.is_output_truncated);
    let parsed: serde_json::Value = serde_json::from_str(&output.standard_output)?;
    assert_eq!(parsed["padding"].as_str().map(str::len), Some(300000));
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn aborting_runner_terminates_descendants() -> Result<(), Box<dyn std::error::Error>> {
    use melcora_lib::{ProcessRequest, ProcessRunner, SystemProcessRunner};
    use std::{sync::Arc, time::Duration};
    use tokio_util::sync::CancellationToken;
    let dir = TempDir::new()?;
    let marker = dir.path().join("orphan.txt");
    let request = ProcessRequest::new(
        "/bin/sh",
        vec![
            "-c".to_owned(),
            "(sleep 1; printf orphan > \"$1\") & printf 'ready\\n'; wait".to_owned(),
            "melcora-test".to_owned(),
            marker.to_string_lossy().into_owned(),
        ],
    );
    let ready = Arc::new(tokio::sync::Notify::new());
    let notify = Arc::clone(&ready);
    let callback = Arc::new(move |line: &str| {
        if line == "ready" {
            notify.notify_one();
        }
    });
    let running = tokio::spawn(async move {
        SystemProcessRunner::new()
            .run(request, CancellationToken::new(), Some(callback))
            .await
    });
    tokio::time::timeout(Duration::from_secs(3), ready.notified()).await?;
    running.abort();
    let _ = running.await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!marker.exists());
    Ok(())
}

struct StubTools(std::path::PathBuf);
impl melcora_lib::ToolLocator for StubTools {
    fn ffmpeg_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
    fn ffprobe_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
    fn qaac_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
    fn refalac_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
    fn mkvmerge_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
    fn image_magick_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
    fn libre_office_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
    fn ytdlp_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
    fn deno_path(&self) -> melcora_lib::Result<std::path::PathBuf> {
        Ok(self.0.clone())
    }
}

struct StubDownloadRunner(String);
#[async_trait::async_trait]
impl melcora_lib::ProcessRunner for StubDownloadRunner {
    async fn run(
        &self,
        request: melcora_lib::ProcessRequest,
        _: tokio_util::sync::CancellationToken,
        _: Option<melcora_lib::process::OutputCallback>,
    ) -> melcora_lib::Result<melcora_lib::ProcessOutput> {
        let mut stdout = self.0.clone();
        if let Some(encoded) = stdout.trim().strip_prefix("melcora-result:") {
            let original: std::path::PathBuf = serde_json::from_str(encoded)
                .map_err(|error| melcora_lib::MelcoraError::InvalidInput(error.to_string()))?;
            if let Some(template) = request.arguments.windows(2).find(|args| args[0] == "-o") {
                let parent = std::path::Path::new(&template[1]).parent().ok_or_else(|| {
                    melcora_lib::MelcoraError::InvalidInput("Output parent missing".into())
                })?;
                let target = parent.join("result.mp4");
                fs::copy(&original, &target)?;
                stdout = format!(
                    "melcora-result:{}\n",
                    serde_json::to_string(&target).map_err(|error| {
                        melcora_lib::MelcoraError::InvalidInput(error.to_string())
                    })?
                );
            }
        }
        Ok(melcora_lib::ProcessOutput {
            exit_code: 0,
            standard_output: stdout,
            standard_error: String::new(),
            is_output_truncated: false,
        })
    }
}

#[tokio::test]
async fn ytdlp_accepts_only_announced_nonempty_output() -> Result<(), Box<dyn std::error::Error>> {
    use melcora_lib::{DownloadRequest, MediaDownloader, PortablePaths, YtdlpDownloader};
    use std::sync::Arc;
    use tokio_util::sync::CancellationToken;
    let dir = TempDir::new()?;
    let stub = dir.path().join("stub");
    fs::write(&stub, b"stub")?;
    let output = dir.path().join("result.mp4");
    let marker = format!("melcora-result:{}\n", serde_json::to_string(&output)?);
    for (stdout, content, expected_ok) in [
        (String::new(), None, false),
        (marker.clone(), Some(""), false),
        (marker, Some("media"), true),
    ] {
        if let Some(content) = content {
            fs::write(&output, content)?;
        }
        let downloader = YtdlpDownloader::new(
            Arc::new(StubTools(stub.clone())),
            Arc::new(StubDownloadRunner(stdout)),
            Arc::new(PortablePaths::from_base_dir(dir.path())),
        );
        let result = downloader
            .download(
                DownloadRequest {
                    url: "https://example.com/v".to_owned(),
                    output_directory: dir.path().to_path_buf(),
                    format_selector: "best".to_owned(),
                    audio_convert_format: None,
                    extra_flags: None,
                },
                Arc::new(|_| {}),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result.is_ok(), expected_ok, "{result:?}");
    }
    Ok(())
}

#[test]
fn downloader_logs_hide_secrets_in_file_and_subscriber() -> Result<(), Box<dyn std::error::Error>> {
    use melcora_lib::{FileLogService, LogLevel};
    use std::sync::{Arc, Mutex};
    let dir = TempDir::new()?;
    let log = FileLogService::new(dir.path());
    let entries = Arc::new(Mutex::new(Vec::new()));
    let received = Arc::clone(&entries);
    log.subscribe(Arc::new(move |entry| {
        if let Ok(mut guard) = received.lock() {
            guard.push(entry.clone());
        }
    }));
    log.log_message_with_source(
        LogLevel::Error,
        "Downloader",
        "Error https://user:password@example.com/video?token=secret#fragment",
        "stderr: https://example.com/v?signature=hidden",
    );
    drop(log);
    let file = fs::read_to_string(dir.path().join("app.log"))?;
    let event = format!("{:?}", entries.lock().map_err(|error| error.to_string())?);
    for text in [file, event] {
        for secret in ["password", "secret", "hidden", "fragment"] {
            assert!(!text.contains(secret));
        }
        assert!(text.contains("https://example.com/video"));
    }
    Ok(())
}

#[test]
fn netrc_guard_removes_only_its_own_file() -> Result<(), Box<dyn std::error::Error>> {
    use melcora_lib::downloader::netrc::NetrcGuard;
    let dir = TempDir::new()?;
    let first = NetrcGuard::new(dir.path(), "https://example.com", "login", "password")?;
    let second = NetrcGuard::new(dir.path(), "https://example.com", "other", "secret")?;
    let first_path = first.path().to_path_buf();
    assert!(first_path.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&first_path)?.permissions().mode() & 0o777,
            0o600
        );
    }
    drop(first);
    assert!(!first_path.exists());
    assert!(second.path().is_file());
    Ok(())
}

#[test]
fn undecryptable_password_is_preserved_but_cannot_be_selected()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let data = dir.path().join("auth_data.json");
    fs::write(
        &data,
        r#"{"AuthPresets":[{"Name":"Corrupted","Url":"https://example.com","Login":"user","Password":"v2:invalid"}],"SelectedAuthPresetIndex":0}"#,
    )?;
    let store = AuthStore::load_from_paths(data.clone(), dir.path().join("auth_data.key"));
    assert!(store.selected_preset().is_none());
    store.save()?;
    assert!(fs::read_to_string(data)?.contains("v2:invalid"));
    Ok(())
}

#[test]
fn decrypt_does_not_replace_a_corrupt_or_missing_master_key()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let key = dir.path().join("auth_data.key");
    let encrypted = crypto::encrypt("password", &key)?;
    fs::write(&key, "corrupted")?;
    assert!(crypto::decrypt(&encrypted, &key).is_err());
    assert_eq!(fs::read_to_string(&key)?, "corrupted");
    fs::remove_file(&key)?;
    assert!(crypto::decrypt(&encrypted, &key).is_err());
    assert!(!key.exists());
    Ok(())
}

#[test]
fn netrc_files_are_unique_and_credentials_cannot_inject_tokens()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let first = write_netrc(dir.path(), "https://example.com", "user name", "pass word")?;
    let second = write_netrc(dir.path(), "https://example.com", "other", "secret")?;
    assert_ne!(first, second);
    assert!(fs::read_to_string(first)?.contains("login \"user name\" password \"pass word\""));
    assert!(
        write_netrc(
            dir.path(),
            "https://example.com",
            "user\n machine evil",
            "pass"
        )
        .is_err()
    );
    Ok(())
}

struct CancelledDownloadRunner;
#[async_trait::async_trait]
impl melcora_lib::ProcessRunner for CancelledDownloadRunner {
    async fn run(
        &self,
        request: melcora_lib::ProcessRequest,
        _: tokio_util::sync::CancellationToken,
        _: Option<melcora_lib::process::OutputCallback>,
    ) -> melcora_lib::Result<melcora_lib::ProcessOutput> {
        let template = request
            .arguments
            .windows(2)
            .find(|args| args[0] == "-o")
            .ok_or_else(|| {
                melcora_lib::MelcoraError::InvalidInput("Output template missing".into())
            })?;
        let parent = std::path::Path::new(&template[1]).parent().ok_or_else(|| {
            melcora_lib::MelcoraError::InvalidInput("Output parent missing".into())
        })?;
        fs::write(parent.join("interrupted.mp4.part"), b"partial")?;
        Err(melcora_lib::MelcoraError::Cancelled)
    }
}

#[tokio::test]
async fn cancelled_download_cleans_only_its_intermediates() -> Result<(), Box<dyn std::error::Error>>
{
    use melcora_lib::{DownloadRequest, MediaDownloader, PortablePaths, YtdlpDownloader};
    use std::sync::Arc;
    let dir = TempDir::new()?;
    let destination = dir.path().join("output");
    fs::create_dir(&destination)?;
    let existing = destination.join("keep.mp4");
    fs::write(&existing, b"existing")?;
    let stub = dir.path().join("stub");
    fs::write(&stub, b"stub")?;
    let downloader = YtdlpDownloader::new(
        Arc::new(StubTools(stub)),
        Arc::new(CancelledDownloadRunner),
        Arc::new(PortablePaths::from_base_dir(dir.path())),
    );
    let result = downloader
        .download(
            DownloadRequest {
                url: "https://example.com/v".into(),
                output_directory: destination.clone(),
                format_selector: "best".into(),
                audio_convert_format: None,
                extra_flags: None,
            },
            Arc::new(|_| {}),
            tokio_util::sync::CancellationToken::new(),
        )
        .await;
    assert!(matches!(result, Err(melcora_lib::MelcoraError::Cancelled)));
    assert_eq!(fs::read(&existing)?, b"existing");
    assert_eq!(fs::read_dir(&destination)?.count(), 1);
    Ok(())
}
