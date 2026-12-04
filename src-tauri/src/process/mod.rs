//! Асинхронный запуск внешних процессов с потоковым чтением вывода,
//! таймаутом, отменой и завершением всего дерева дочерних процессов.

pub mod buffer;
pub mod encoding;
pub mod pause;
pub mod tree;

pub use pause::{PauseController, current_pause_controller, with_pause_controller};

use crate::error::{MelcoraError, Result};
use async_trait::async_trait;
use buffer::{MAX_CAPTURED_BYTES, OutputBuffer, redact_arguments, truncate_for_log};
use encoding::decode_output;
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

/// Таймаут дочитывания каналов stdout/stderr после принудительной остановки процесса,
/// чтобы подвисший внучатый процесс с унаследованным дескриптором не блокировал возврат.
const STREAM_DRAIN_AFTER_KILL_TIMEOUT: Duration = Duration::from_millis(500);

/// Потокобезопасный обратный вызов для получения строк вывода процесса в реальном времени.
pub type OutputCallback = Arc<dyn Fn(&str) + Send + Sync>;

/// Кодировка вывода внешнего процесса.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputEncoding {
    /// Кодировка UTF-8 (по умолчанию).
    #[default]
    Utf8,
    /// Кодировка Windows-1251 (CP1251).
    Windows1251,
}

/// Параметры запуска внешнего процесса через [`ProcessRunner`].
#[derive(Debug, Clone)]
pub struct ProcessRequest {
    /// Абсолютный путь к исполняемому файлу.
    pub executable_path: PathBuf,
    /// Аргументы командной строки списком (без ручного экранирования).
    pub arguments: Vec<String>,
    /// Дополнительные переменные окружения для дочернего процесса.
    pub environment_variables: BTreeMap<String, String>,
    /// Максимальное время выполнения процесса (`None` — без ограничения).
    pub timeout: Option<Duration>,
    /// Кодировка декодирования stdout и stderr.
    pub output_encoding: OutputEncoding,
    /// Накапливать ли stdout/stderr в памяти для итогового результата.
    pub capture_output: bool,
}

impl ProcessRequest {
    /// Создаёт базовый запрос запуска процесса с параметрами по умолчанию.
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

/// Результат выполнения внешнего процесса.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    /// Код завершения процесса (`0` означает успешное завершение).
    pub exit_code: i32,
    /// Накопленный стандартный вывод (или его хвост при превышении лимита).
    pub standard_output: String,
    /// Накопленный поток ошибок (или его хвост при превышении лимита).
    pub standard_error: String,
    /// Признак усечения вывода из-за превышения лимита буфера.
    pub is_output_truncated: bool,
}

impl ProcessOutput {
    /// Возвращает `true`, если процесс завершился с кодом `0`.
    #[must_use]
    pub const fn is_success(&self) -> bool {
        self.exit_code == 0
    }
}

/// Контракт безопасного запуска внешних процессов.
#[async_trait]
pub trait ProcessRunner: Send + Sync {
    /// Запускает процесс по описанию `request` и ожидает завершения.
    async fn run(
        &self,
        request: ProcessRequest,
        cancellation_token: CancellationToken,
        on_output: Option<OutputCallback>,
    ) -> Result<ProcessOutput>;
}

/// Реализация [`ProcessRunner`] на базе `tokio::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProcessRunner;

impl SystemProcessRunner {
    /// Создаёт новый экземпляр запускателя процессов.
    #[must_use]
    pub const fn new() -> Self {
        Self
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
        let exe_display = request.executable_path.display().to_string();
        let exe_name = request
            .executable_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&exe_display);
        debug!(
            exe = %exe_display,
            args = %redact_arguments(&request.arguments),
            "Запуск внешнего процесса"
        );

        let pause = current_pause_controller();
        if let Some(ctrl) = &pause {
            ctrl.wait_if_paused(&cancellation_token).await?;
        }

        let mut command = Command::new(&request.executable_path);
        command
            .args(&request.arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_command(&mut command);

        for (key, value) in &request.environment_variables {
            command.env(key, value);
        }

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                error!(
                    error = %err,
                    exe = %exe_display,
                    "Не удалось запустить внешний процесс"
                );
                return Err(MelcoraError::ProcessFailed {
                    executable: exe_display,
                    exit_code: None,
                    message: format!("Не удалось запустить процесс: {err}"),
                });
            }
        };

        let pid = child.id();
        debug!(?pid, exe = %exe_display, "Внешний процесс запущен");

        let mut tree_guard = ProcessTreeGuard::attach(&child);
        let _pause_guard = pause
            .as_ref()
            .map(|ctrl| ctrl.register(&tree_guard.share_handle()));

        let stdout_task = child.stdout.take().map(|reader| {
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

        let was_interrupted = wait_outcome.is_err();
        let (stdout_text, stdout_truncated) = collect_stream(stdout_task, was_interrupted).await;
        let (stderr_text, stderr_truncated) = collect_stream(stderr_task, was_interrupted).await;

        let exit_status = wait_outcome?;
        let exit_code = exit_status.code().unwrap_or(-1);

        if exit_code != 0 {
            warn!(
                tool_bin = %exe_name,
                exit_code,
                stderr = %truncate_for_log(&stderr_text),
                "Утилита «{exe_name}» завершилась с кодом {exit_code}"
            );
        } else {
            debug!(tool_bin = %exe_name, exit_code, "Внешний процесс успешно завершён");
        }

        Ok(ProcessOutput {
            exit_code,
            standard_output: stdout_text,
            standard_error: stderr_text,
            is_output_truncated: stdout_truncated || stderr_truncated,
        })
    }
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
                "Получен запрос на отмену; дерево дочерних процессов принудительно завершается"
            );
            tree_guard.kill_tree(child).await;
            Err(MelcoraError::Cancelled)
        }
        Err(WaitInterrupt::Timeout(limit)) => {
            warn!(
                ?exe_display,
                timeout_secs = limit.as_secs(),
                "Превышено время ожидания процесса; дерево процессов принудительно завершается"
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
) -> JoinHandle<(String, bool)>
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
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
                    debug!(error = %err, "Чтение потока вывода процесса завершено с ошибкой");
                    break;
                }
            }
        }

        if !pending.is_empty() {
            emit_decoded_line(&pending, encoding, &mut buffer, &on_output);
        }

        let truncated = buffer.is_truncated();
        (buffer.finish(), truncated)
    })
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
    let line = decode_output(raw_bytes, encoding);
    buffer.push_line(&line);
    if let Some(callback) = on_output {
        callback(&line);
    }
}

async fn collect_stream(
    handle: Option<JoinHandle<(String, bool)>>,
    bounded_drain: bool,
) -> (String, bool) {
    let Some(mut task) = handle else {
        return (String::new(), false);
    };

    if !bounded_drain {
        return task.await.unwrap_or_default();
    }

    match tokio::time::timeout(STREAM_DRAIN_AFTER_KILL_TIMEOUT, &mut task).await {
        Ok(res) => res.unwrap_or_default(),
        Err(_) => {
            task.abort();
            (String::new(), true)
        }
    }
}
