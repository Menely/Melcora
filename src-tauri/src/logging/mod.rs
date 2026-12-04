//! Потокобезопасный журнал приложения с неблокирующей ограниченной очередью,
//! подсчётом байтов в памяти для ротации, мостом `tracing` и записью падений (`crash.log`).

pub mod bridge;

pub use bridge::{install_tracing_bridge, tool_span, with_tool_log_context};

/// Источник сообщений по умолчанию для системных событий оболочки.
pub const DEFAULT_LOG_SOURCE: &str = "System";

use chrono::Local;
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};
use std::thread::{self, JoinHandle};

const MAX_LOG_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_BACKUP_FILES: usize = 5;
const MAX_CRASH_BACKUP_FILES: usize = 3;
const LOG_QUEUE_CAPACITY: usize = 20_000;
const LOG_FILE_NAME: &str = "app.log";
const CRASH_FILE_NAME: &str = "crash.log";

static CRASH_HOOK_ONCE: Once = Once::new();

/// Уровни детализации сообщений журнала приложения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LogLevel {
    /// Трассировка (`TRC`).
    Trace,
    /// Отладка (`DBG`).
    Debug,
    /// Информационное сообщение (`INF`).
    Information,
    /// Предупреждение (`WRN`).
    Warning,
    /// Ошибка (`ERR`).
    Error,
    /// Критический сбой (`CRT`).
    Critical,
}

impl LogLevel {
    /// Возвращает трёхбуквенный код уровня для файла и интерфейса журнала.
    #[must_use]
    pub const fn short_code(self) -> &'static str {
        match self {
            Self::Trace => "TRC",
            Self::Debug => "DBG",
            Self::Information => "INF",
            Self::Warning => "WRN",
            Self::Error => "ERR",
            Self::Critical => "CRT",
        }
    }
}

/// Единичная запись журнала приложения для файла и UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LogEntry {
    /// Отметка времени в формате `"HH:MM:SS"` для отображения в интерфейсе.
    pub formatted_timestamp: String,
    /// Полная отметка времени для записи в файл (`YYYY-MM-DD HH:MM:SS`).
    pub full_timestamp: String,
    /// Уровень сообщения (`TRC`, `DBG`, `INF`, `WRN`, `ERR`, `CRT`).
    pub level: String,
    /// Источник записи (тег инструмента, например `Converter`, `Downloader`, или `System`).
    #[serde(default = "default_log_source")]
    pub source: String,
    /// Текст сообщения.
    pub message: String,
    /// Дополнительная информация об ошибке или пустая строка.
    pub exception_info: String,
}

fn default_log_source() -> String {
    DEFAULT_LOG_SOURCE.to_owned()
}

/// Приёмник сообщений журнала для рассылки в интерфейс и записи на диск.
pub trait LogSink: Send + Sync {
    /// Отправляет сформированную запись в журнал.
    fn publish(&self, entry: LogEntry);
}

/// Подписчик на живые записи журнала для отображения в интерфейсе.
pub type LogSubscriber = Arc<dyn Fn(&LogEntry) + Send + Sync>;

enum WriterCommand {
    Line(String),
}

/// Асинхронный сервис журналирования с фоновым потоком записи и пакетным сбросом буфера.
pub struct FileLogService {
    sender: Option<Sender<WriterCommand>>,
    subscribers: Mutex<Vec<LogSubscriber>>,
    writer_thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for FileLogService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileLogService").finish_non_exhaustive()
    }
}

impl FileLogService {
    /// Создаёт сервис журналирования и запускает фоновый поток записи в `logs_dir`.
    #[must_use]
    pub fn new(logs_dir: impl Into<PathBuf>) -> Self {
        let dir = logs_dir.into();
        let (sender, receiver) = bounded::<WriterCommand>(LOG_QUEUE_CAPACITY);

        let writer_thread = thread::Builder::new()
            .name("melcora-log-writer".to_owned())
            .spawn(move || writer_loop(&dir, &receiver))
            .ok();

        Self {
            sender: Some(sender),
            subscribers: Mutex::new(Vec::new()),
            writer_thread,
        }
    }

    /// Подписывает обработчик на получение новых сообщений журнала.
    pub fn subscribe(&self, subscriber: LogSubscriber) {
        if let Ok(mut list) = self.subscribers.lock() {
            list.push(subscriber);
        }
    }

    /// Записывает сообщение указанного уровня (с системным источником) в журнал.
    pub fn log_message(&self, level: LogLevel, message: impl Into<String>, exception_info: &str) {
        self.log_message_with_source(level, DEFAULT_LOG_SOURCE, message, exception_info);
    }

    /// Записывает сообщение указанного уровня и источника в журнал и оповещает подписчиков.
    pub fn log_message_with_source(
        &self,
        level: LogLevel,
        source: impl Into<String>,
        message: impl Into<String>,
        exception_info: &str,
    ) {
        let now = Local::now();
        let src_text = source.into();
        let clean_source = if src_text.trim().is_empty() {
            DEFAULT_LOG_SOURCE.to_owned()
        } else {
            src_text
        };
        let entry = LogEntry {
            formatted_timestamp: now.format("%H:%M:%S").to_string(),
            full_timestamp: now.format("%Y-%m-%d %H:%M:%S").to_string(),
            level: level.short_code().to_owned(),
            source: clean_source,
            message: message.into(),
            exception_info: exception_info.to_owned(),
        };

        self.publish(entry);
    }

    fn notify_subscribers(&self, entry: &LogEntry) {
        let snapshot: Vec<LogSubscriber> = match self.subscribers.lock() {
            Ok(list) => list.clone(),
            Err(_) => return,
        };

        for handler in snapshot {
            handler(entry);
        }
    }
}

impl LogSink for FileLogService {
    fn publish(&self, mut entry: LogEntry) {
        entry.message = crate::process::buffer::redact_urls(&entry.message);
        entry.exception_info = crate::process::buffer::redact_urls(&entry.exception_info);
        self.notify_subscribers(&entry);

        let mut line = format!(
            "[{}] [{}] [{}] {}",
            entry.full_timestamp, entry.level, entry.source, entry.message
        );
        if !entry.exception_info.is_empty() {
            line.push('\n');
            line.push_str(&entry.exception_info);
        }

        // При переполнении очереди запись отбрасывается без блокировки потоков чтения процессов.
        if let Some(sender) = &self.sender
            && let Err(TrySendError::Full(_)) = sender.try_send(WriterCommand::Line(line))
        {}
    }
}

impl Drop for FileLogService {
    fn drop(&mut self) {
        if let Ok(mut subs) = self.subscribers.lock() {
            subs.clear();
        }
        drop(self.sender.take());
        if let Some(handle) = self.writer_thread.take() {
            let _ = handle.join();
        }
    }
}

/// Однократно устанавливает глобальный перехватчик паник, сохраняющий отчёт
/// в `logs_dir/crash.log` с ограничением числа архивных копий.
pub fn install_crash_hook(logs_dir: PathBuf) {
    CRASH_HOOK_ONCE.call_once(|| {
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic_info| {
            let _ = write_crash_report(&logs_dir, &panic_info.to_string());
            previous_hook(panic_info);
        }));
    });
}

fn write_crash_report(logs_dir: &Path, report: &str) -> std::io::Result<()> {
    fs::create_dir_all(logs_dir)?;
    let crash_path = logs_dir.join(CRASH_FILE_NAME);
    if fs::metadata(&crash_path).is_ok_and(|m| m.len() > MAX_LOG_FILE_BYTES) {
        rotate_file(&crash_path, "crash_", MAX_CRASH_BACKUP_FILES)?;
    }

    let now = Local::now();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&crash_path)?;
    writeln!(file, "[{}] [CRT] {report}", now.format("%Y-%m-%d %H:%M:%S"))?;
    file.flush()
}

struct ActiveWriter {
    writer: BufWriter<File>,
    bytes_written: u64,
}

fn writer_loop(logs_dir: &Path, receiver: &Receiver<WriterCommand>) {
    let log_path = logs_dir.join(LOG_FILE_NAME);
    let mut active = open_log_writer(logs_dir, &log_path);

    while let Ok(first) = receiver.recv() {
        handle_command(first, logs_dir, &log_path, &mut active);
        // Вычитываем накопленную пачку; закрытый канал сначала отдаёт принятые записи.
        while let Ok(command) = receiver.try_recv() {
            handle_command(command, logs_dir, &log_path, &mut active);
        }
        if let Some(ref mut state) = active {
            let _ = state.writer.flush();
        }
    }
    if let Some(ref mut state) = active {
        let _ = state.writer.flush();
    }
}

fn handle_command(
    cmd: WriterCommand,
    logs_dir: &Path,
    log_path: &Path,
    active: &mut Option<ActiveWriter>,
) {
    match cmd {
        WriterCommand::Line(line) => {
            if active.is_none() {
                *active = open_log_writer(logs_dir, log_path);
            }

            if let Some(state) = active {
                if writeln!(state.writer, "{line}").is_ok() {
                    state.bytes_written = state.bytes_written.saturating_add(line.len() as u64 + 1);
                }

                if state.bytes_written > MAX_LOG_FILE_BYTES {
                    let _ = state.writer.flush();
                    *active = None;
                    let _ = rotate_file(log_path, "app_", MAX_BACKUP_FILES);
                    *active = open_log_writer(logs_dir, log_path);
                }
            }
        }
    }
}

fn open_log_writer(logs_dir: &Path, log_path: &Path) -> Option<ActiveWriter> {
    fs::create_dir_all(logs_dir).ok()?;
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .ok()?;
    let initial_len = file.metadata().map(|m| m.len()).unwrap_or(0);
    Some(ActiveWriter {
        writer: BufWriter::new(file),
        bytes_written: initial_len,
    })
}

fn rotate_file(file_path: &Path, backup_prefix: &str, max_backups: usize) -> std::io::Result<()> {
    let Some(dir) = file_path.parent() else {
        return Ok(());
    };

    let now = Local::now();
    let pid = std::process::id();
    let backup_name = format!("{backup_prefix}{}_{pid}.log", now.format("%Y%m%d_%H%M%S"));
    fs::rename(file_path, dir.join(backup_name))?;

    purge_old_backups(dir, backup_prefix, max_backups)
}

fn purge_old_backups(dir: &Path, prefix: &str, max_backups: usize) -> std::io::Result<()> {
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        if name.starts_with(prefix) && name.ends_with(".log") {
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            entries.push((modified, path));
        }
    }

    entries.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, old_path) in entries.into_iter().skip(max_backups) {
        let _ = fs::remove_file(old_path);
    }

    Ok(())
}

#[cfg(test)]
mod regression_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn full_queue_shutdown_completes_after_all_accepted_lines()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::TempDir::new()?;
        let (sender, receiver) = bounded(1);
        sender.send(WriterCommand::Line("сохранено".to_owned()))?;
        let (release, start) = std::sync::mpsc::channel();
        let path = dir.path().to_path_buf();
        let worker = thread::spawn(move || {
            let _ = start.recv();
            writer_loop(&path, &receiver);
        });
        let service = FileLogService {
            sender: Some(sender),
            subscribers: Mutex::new(Vec::new()),
            writer_thread: Some(worker),
        };
        let (finished, done) = std::sync::mpsc::channel();
        thread::spawn(move || {
            drop(service);
            let _ = finished.send(());
        });
        thread::sleep(Duration::from_millis(50));
        release.send(())?;
        assert!(done.recv_timeout(Duration::from_secs(2)).is_ok());
        assert!(fs::read_to_string(dir.path().join("app.log"))?.contains("сохранено"));
        Ok(())
    }
}
