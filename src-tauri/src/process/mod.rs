//! Asynchronous external process execution with streaming output capture,
//! timeouts, cancellation, and full child process tree termination.

pub mod buffer;
pub mod encoding;
pub mod pause;
pub mod tree;

pub use pause::{PauseController, current_pause_controller, with_pause_controller};

use crate::error::{MelcoraError, Result};
use async_trait::async_trait;
use buffer::{MAX_CAPTURED_BYTES, OutputBuffer, redact_arguments, redact_urls, truncate_for_log};
use encoding::decode_output_borrowed;
use pause::PauseController as PauseCtrl;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, warn};
use tree::{ProcessTreeGuard, configure_command};

/// Timeout for draining stdout/stderr pipes after a forced process kill,
/// so a hung grandchild inheriting a pipe handle does not block return.
const STREAM_DRAIN_AFTER_KILL_TIMEOUT: Duration = Duration::from_millis(500);

/// Maximum size of structured stdout output (16 MiB).
pub const MAX_STRUCTURED_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

/// Thread-safe callback for receiving process output lines in real time.
pub type OutputCallback = Arc<dyn Fn(&str) + Send + Sync>;

/// Character encoding of external process output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputEncoding {
    /// UTF-8 encoding (default).
    #[default]
    Utf8,
    /// Windows-1251 (CP1251) encoding.
    Windows1251,
}

/// Parameters for launching an external process via [`ProcessRunner`].
#[derive(Debug, Clone)]
pub struct ProcessRequest {
    /// Absolute path to the executable.
    pub executable_path: PathBuf,
    /// Command-line arguments as a list (without manual quoting).
    pub arguments: Vec<String>,
    /// Additional environment variables for the child process.
    pub environment_variables: BTreeMap<String, String>,
    /// Maximum process execution duration (`None` for unlimited).
    pub timeout: Option<Duration>,
    /// Encoding used to decode stdout and stderr.
    pub output_encoding: OutputEncoding,
    /// Whether to buffer stdout/stderr in memory for the final result.
    pub capture_output: bool,
}

impl ProcessRequest {
    /// Creates a basic process launch request with default parameters.
    #[must_use]
    pub fn new(executable_path: impl Into<PathBuf>, arguments: Vec<String>) -> Self {
        Self {
            executable_path: executable_path.into(),
            arguments,
            environment_variables: BTreeMap::new(),
            timeout: None,
            output_encoding: OutputEncoding::Utf8,
            capture_output: true,
        }
    }
}

/// Execution result of an external process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    /// Process exit code (`0` indicates success).
    pub exit_code: i32,
    /// Captured standard output (or its tail if the buffer limit was exceeded).
    pub standard_output: String,
    /// Captured standard error (or its tail if the buffer limit was exceeded).
    pub standard_error: String,
    /// Indicates whether output was truncated due to exceeding the buffer limit.
    pub is_output_truncated: bool,
}

impl ProcessOutput {
    /// Returns `true` if the process exited with code `0`.
    #[must_use]
    pub const fn is_success(&self) -> bool {
        self.exit_code == 0
    }
}

/// Contract for safely executing external processes.
#[async_trait]
pub trait ProcessRunner: Send + Sync {
    /// Launches a process according to `request` and awaits completion.
    async fn run(
        &self,
        request: ProcessRequest,
        cancellation_token: CancellationToken,
        on_output: Option<OutputCallback>,
    ) -> Result<ProcessOutput>;

    /// Captures structured stdout without line-splitting or diagnostic notices.
    /// Returns an error rather than corrupted data if the limit is exceeded.
    async fn run_structured(
        &self,
        request: ProcessRequest,
        cancellation_token: CancellationToken,
    ) -> Result<ProcessOutput> {
        let output = self.run(request, cancellation_token, None).await?;
        if output.is_output_truncated {
            return Err(MelcoraError::InvalidInput(
                "Structured tool output was truncated.".to_owned(),
            ));
        }
        Ok(output)
    }
}

/// [`ProcessRunner`] implementation backed by `tokio::process::Command`.
#[derive(Debug, Default, Clone)]
pub struct SystemProcessRunner {
    temp_directory: Option<PathBuf>,
}

impl SystemProcessRunner {
    /// Creates a new process runner instance.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            temp_directory: None,
        }
    }
    /// Creates a runner with an isolated temporary environment for child tools.
    pub fn with_temp_directory(directory: PathBuf) -> Self {
        Self {
            temp_directory: Some(directory),
        }
    }
}

#[async_trait]
impl ProcessRunner for SystemProcessRunner {
    async fn run(
        &self,
        request: ProcessRequest,
        cancellation_token: CancellationToken,
        on_output: Option<OutputCallback>,
    ) -> Result<ProcessOutput> {
        run_process(
            request,
            cancellation_token,
            on_output,
            false,
            self.temp_directory.as_deref(),
        )
        .await
    }

    async fn run_structured(
        &self,
        request: ProcessRequest,
        cancellation_token: CancellationToken,
    ) -> Result<ProcessOutput> {
        run_process(
            request,
            cancellation_token,
            None,
            true,
            self.temp_directory.as_deref(),
        )
        .await
    }
}

async fn run_process(
    request: ProcessRequest,
    cancellation_token: CancellationToken,
    on_output: Option<OutputCallback>,
    structured_stdout: bool,
    temp_directory: Option<&std::path::Path>,
) -> Result<ProcessOutput> {
    let exe_display = request.executable_path.display().to_string();
    let exe_name = request
        .executable_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&exe_display);
    debug!(
        exe = %exe_display,
        args = %redact_arguments(&request.arguments),
        "Starting external process"
    );

    let pause = current_pause_controller();
    if let Some(ctrl) = &pause {
        ctrl.wait_if_paused(&cancellation_token).await?;
    }

    let executable = if request.executable_path.is_relative()
        && request.executable_path.components().count() > 1
    {
        std::path::absolute(&request.executable_path)?
    } else {
        request.executable_path.clone()
    };
    let mut command = Command::new(&executable);
    command
        .args(&request.arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_command(&mut command);

    for (key, value) in &request.environment_variables {
        command.env(key, value);
    }

    let workspace = temp_directory
        .map(crate::portable::environment::ProcessWorkspace::create)
        .transpose()?;
    if let (Some(root), Some(workspace)) = (temp_directory, workspace.as_ref()) {
        command.current_dir(workspace.path());
        command.env_remove("FFREPORT");
        command.envs(crate::portable::environment::child_environment(
            root,
            workspace.path(),
        ));
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            error!(
                error = %err,
                exe = %exe_display,
                "Failed to spawn external process"
            );
            return Err(MelcoraError::ProcessFailed {
                executable: exe_display,
                exit_code: None,
                message: format!("Failed to spawn process: {err}"),
            });
        }
    };

    let pid = child.id();
    debug!(?pid, exe = %exe_display, "External process started");

    let mut tree_guard = ProcessTreeGuard::attach(&child);
    let _pause_guard = pause
        .as_ref()
        .map(|ctrl| ctrl.register(&tree_guard.share_handle()));

    let stdout_task = child.stdout.take().map(|reader| {
        if structured_stdout {
            return spawn_structured_reader(reader);
        }
        spawn_stream_reader(
            reader,
            request.output_encoding,
            request.capture_output,
            on_output.clone(),
        )
    });
    let stderr_task = child.stderr.take().map(|reader| {
        spawn_stream_reader(
            reader,
            request.output_encoding,
            request.capture_output,
            on_output,
        )
    });

    let wait_outcome = wait_with_timeout_and_cancel(
        &mut child,
        &mut tree_guard,
        &exe_display,
        request.timeout,
        &cancellation_token,
        pause.as_deref(),
    )
    .await;

    let ((stdout_text, stdout_truncated), (stderr_text, stderr_truncated)) = tokio::join!(
        collect_stream(stdout_task, &cancellation_token),
        collect_stream(stderr_task, &cancellation_token),
    );
    if cancellation_token.is_cancelled() {
        tree_guard.kill_tree(&mut child).await;
        return Err(MelcoraError::Cancelled);
    }
    let exit_status = wait_outcome?;
    if structured_stdout && stdout_truncated {
        tree_guard.kill_tree(&mut child).await;
        return Err(MelcoraError::InvalidInput(format!(
            "Failed to capture full structured stdout (exceeded {MAX_STRUCTURED_OUTPUT_BYTES} byte limit or drain timed out)."
        )));
    }
    let exit_code = exit_status.code().unwrap_or(-1);

    if exit_code != 0 {
        warn!(
            tool_bin = %exe_name,
            exit_code,
            stderr = %truncate_for_log(&redact_urls(&stderr_text)),
            "Tool '{exe_name}' exited with code {exit_code}"
        );
    } else {
        debug!(tool_bin = %exe_name, exit_code, "External process finished successfully");
    }

    Ok(ProcessOutput {
        exit_code,
        standard_output: stdout_text,
        standard_error: stderr_text,
        is_output_truncated: stdout_truncated || stderr_truncated,
    })
}

async fn wait_with_timeout_and_cancel(
    child: &mut tokio::process::Child,
    tree_guard: &mut ProcessTreeGuard,
    exe_display: &str,
    timeout: Option<Duration>,
    cancellation_token: &CancellationToken,
    pause: Option<&PauseCtrl>,
) -> Result<std::process::ExitStatus> {
    let valid_timeout = timeout.filter(|d| !d.is_zero());

    let outcome: std::result::Result<std::io::Result<std::process::ExitStatus>, WaitInterrupt> =
        match (valid_timeout, pause) {
            (Some(limit), Some(ctrl)) => {
                wait_with_pausable_timeout(child, limit, cancellation_token, ctrl).await
            }
            (Some(limit), None) => {
                tokio::select! {
                    biased;
                    () = cancellation_token.cancelled() => Err(WaitInterrupt::Cancelled),
                    () = tokio::time::sleep(limit) => Err(WaitInterrupt::Timeout(limit)),
                    status = child.wait() => Ok(status),
                }
            }
            (None, _) => {
                tokio::select! {
                    biased;
                    () = cancellation_token.cancelled() => Err(WaitInterrupt::Cancelled),
                    status = child.wait() => Ok(status),
                }
            }
        };

    match outcome {
        Ok(Ok(status)) => Ok(status),
        Ok(Err(err)) => {
            tree_guard.kill_tree(child).await;
            Err(MelcoraError::Io(err))
        }
        Err(WaitInterrupt::Cancelled) => {
            warn!(
                ?exe_display,
                "Cancellation requested; terminating child process tree"
            );
            tree_guard.kill_tree(child).await;
            Err(MelcoraError::Cancelled)
        }
        Err(WaitInterrupt::Timeout(limit)) => {
            warn!(
                ?exe_display,
                timeout_secs = limit.as_secs(),
                "Process timed out; terminating child process tree"
            );
            tree_guard.kill_tree(child).await;
            Err(MelcoraError::Timeout {
                operation: exe_display.to_owned(),
                timeout_secs: limit.as_secs(),
            })
        }
    }
}

enum WaitInterrupt {
    Cancelled,
    Timeout(Duration),
}

async fn wait_with_pausable_timeout(
    child: &mut tokio::process::Child,
    limit: Duration,
    cancellation_token: &CancellationToken,
    pause: &PauseCtrl,
) -> std::result::Result<std::io::Result<std::process::ExitStatus>, WaitInterrupt> {
    let mut remaining = limit;
    let mut rx = pause.subscribe();
    loop {
        if *rx.borrow_and_update() {
            let channel_closed = tokio::select! {
                biased;
                () = cancellation_token.cancelled() => return Err(WaitInterrupt::Cancelled),
                status = child.wait() => return Ok(status),
                res = rx.wait_for(|paused| !*paused) => res.is_err(),
            };
            if channel_closed {
                return tokio::select! {
                    biased;
                    () = cancellation_token.cancelled() => Err(WaitInterrupt::Cancelled),
                    status = child.wait() => Ok(status),
                };
            }
            continue;
        }

        if remaining.is_zero() {
            return Err(WaitInterrupt::Timeout(limit));
        }

        let started = Instant::now();
        tokio::select! {
            biased;
            () = cancellation_token.cancelled() => return Err(WaitInterrupt::Cancelled),
            status = child.wait() => return Ok(status),
            () = tokio::time::sleep(remaining) => return Err(WaitInterrupt::Timeout(limit)),
            res = rx.wait_for(|paused| *paused) => {
                let _ = res.is_ok();
                remaining = remaining.saturating_sub(started.elapsed());
            }
        }
    }
}

fn spawn_stream_reader<R>(
    mut reader: R,
    encoding: OutputEncoding,
    capture_output: bool,
    on_output: Option<OutputCallback>,
) -> StreamTask
where
    R: AsyncRead + Unpin + Send + 'static,
{
    StreamTask(tokio::spawn(async move {
        let mut buffer = OutputBuffer::new(capture_output);
        let mut chunk = [0_u8; 4096];
        let mut pending = Vec::<u8>::with_capacity(512);

        loop {
            match reader.read(&mut chunk).await {
                Ok(0) => break,
                Ok(n) => {
                    let mut slice = &chunk[..n];
                    while let Some(pos) = slice.iter().position(|&b| b == b'\n' || b == b'\r') {
                        let (head, rest) = slice.split_at(pos);
                        append_bounded(&mut pending, head);
                        if !pending.is_empty() {
                            emit_decoded_line(&pending, encoding, &mut buffer, &on_output);
                            pending.clear();
                        }
                        slice = &rest[1..];
                    }
                    append_bounded(&mut pending, slice);
                }
                Err(err) => {
                    debug!(error = %err, "Process output stream reading ended with error");
                    break;
                }
            }
        }

        if !pending.is_empty() {
            emit_decoded_line(&pending, encoding, &mut buffer, &on_output);
        }

        let truncated = buffer.is_truncated();
        (buffer.finish(), truncated)
    }))
}

#[inline]
fn append_bounded(pending: &mut Vec<u8>, bytes: &[u8]) {
    let remaining = MAX_CAPTURED_BYTES.saturating_sub(pending.len());
    if remaining > 0 && !bytes.is_empty() {
        let take = bytes.len().min(remaining);
        pending.extend_from_slice(&bytes[..take]);
    }
}

fn emit_decoded_line(
    raw_bytes: &[u8],
    encoding: OutputEncoding,
    buffer: &mut OutputBuffer,
    on_output: &Option<OutputCallback>,
) {
    let line = decode_output_borrowed(raw_bytes, encoding);
    buffer.push_line(&line);
    if let Some(callback) = on_output {
        callback(&line);
    }
}

/// Owns the reader task: aborting the outer future does not leave it detached.
struct StreamTask(JoinHandle<(String, bool)>);

impl Drop for StreamTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn spawn_structured_reader<R: AsyncRead + Unpin + Send + 'static>(mut reader: R) -> StreamTask {
    StreamTask(tokio::spawn(async move {
        let mut bytes = Vec::new();
        let mut chunk = [0_u8; 8192];
        let mut incomplete = false;
        loop {
            match reader.read(&mut chunk).await {
                Ok(0) => break,
                Ok(count) => {
                    let remaining = MAX_STRUCTURED_OUTPUT_BYTES.saturating_sub(bytes.len());
                    if count > remaining {
                        incomplete = true;
                    }
                    bytes.extend_from_slice(&chunk[..count.min(remaining)]);
                }
                Err(error) => {
                    warn!(error = %error, "Failed to finish reading structured stdout");
                    incomplete = true;
                    break;
                }
            }
        }
        match String::from_utf8(bytes) {
            Ok(text) => (text, incomplete),
            Err(error) => {
                warn!(error = %error.utf8_error(), "Structured stdout contains invalid UTF-8");
                (String::new(), true)
            }
        }
    }))
}

async fn collect_stream(
    handle: Option<StreamTask>,
    cancellation_token: &CancellationToken,
) -> (String, bool) {
    let Some(mut task) = handle else {
        return (String::new(), false);
    };
    tokio::select! {
        biased;
        () = cancellation_token.cancelled() => (String::new(), true),
        result = tokio::time::timeout(STREAM_DRAIN_AFTER_KILL_TIMEOUT, &mut task.0) => {
            match result {
                Ok(Ok(output)) => output,
                Ok(Err(error)) => {
                    warn!(error = %error, "Output reader task failed");
                    (String::new(), true)
                }
                Err(_) => {
                    warn!("Timed out draining stdout/stderr after process exit");
                    (String::new(), true)
                }
            }
        }
    }
}

#[cfg(test)]
mod regression_tests {
    use super::*;

    #[tokio::test]
    async fn oversized_single_line_reports_truncation() {
        let reader = std::io::Cursor::new(vec![b'x'; MAX_CAPTURED_BYTES + 100]);
        let task = spawn_stream_reader(reader, OutputEncoding::Utf8, true, None);
        let (_, truncated) = collect_stream(Some(task), &CancellationToken::new()).await;
        assert!(truncated);
    }

    #[tokio::test]
    async fn normal_exit_does_not_wait_forever_for_inherited_pipe() {
        let (reader, _writer) = tokio::io::duplex(64);
        let task = spawn_stream_reader(reader, OutputEncoding::Utf8, true, None);
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            collect_stream(Some(task), &CancellationToken::new()),
        )
        .await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn structured_stdout_preserves_large_json_and_rejects_overflow() {
        let json = format!("{{\"padding\":\"{}\"}}", "я".repeat(MAX_CAPTURED_BYTES));
        let task = spawn_structured_reader(std::io::Cursor::new(json.as_bytes().to_vec()));
        let (actual, incomplete) = collect_stream(Some(task), &CancellationToken::new()).await;
        assert!(!incomplete);
        assert_eq!(actual, json);
        assert!(serde_json::from_str::<serde_json::Value>(&actual).is_ok());
        let task = spawn_structured_reader(std::io::Cursor::new(vec![
            b'x';
            MAX_STRUCTURED_OUTPUT_BYTES
                + 1
        ]));
        let (_, incomplete) = collect_stream(Some(task), &CancellationToken::new()).await;
        assert!(incomplete);
    }

    #[tokio::test]
    async fn cancellation_interrupts_drain_immediately() {
        let (reader, _writer) = tokio::io::duplex(64);
        let task = spawn_stream_reader(reader, OutputEncoding::Utf8, true, None);
        let token = CancellationToken::new();
        token.cancel();
        let result = tokio::time::timeout(
            Duration::from_millis(100),
            collect_stream(Some(task), &token),
        )
        .await;
        assert!(result.is_ok());
    }
}
