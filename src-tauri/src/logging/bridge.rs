//! Мост глобального журнала `tracing` в [`FileLogService`],
//! позволяющий направлять события `info!`/`warn!`/`error!` из ядра и общих сервисов
//! в файл `logs/app.log`, общий журнал и локальный журнал конкретного инструмента.

use crate::FileLogService;
use crate::LogLevel;
use crate::tools::resolve_log_source_from_target;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::{Event, Instrument, Level, Metadata, Span, Subscriber, info_span, span};

static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static ACTIVE_TOOL_SPANS: RefCell<Vec<(u64, String)>> = const { RefCell::new(Vec::new()) };
}

/// Создаёт `tracing::Span` с привязкой всех дочерних логов к источнику `tool_tag`.
#[must_use]
pub fn tool_span(tool_tag: &str) -> Span {
    info_span!("melcora_tool", tool_source = tool_tag)
}

/// Выполняет асинхронную операцию инструмента в изолированном контексте логирования `tool_tag`,
/// чтобы даже общие сервисы (`ffmpeg`, `ProcessRunner`) отправляли логи в нужный инструмент.
pub async fn with_tool_log_context<F, T>(tool_tag: &str, future: F) -> T
where
    F: Future<Output = T>,
{
    future.instrument(tool_span(tool_tag)).await
}

struct FileLogTracingSubscriber {
    log_service: Arc<FileLogService>,
    span_sources: Mutex<HashMap<u64, String>>,
}

struct SpanSourceVisitor {
    tool_source: Option<String>,
}

impl Visit for SpanSourceVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "tool_source" {
            let formatted = format!("{value:?}");
            let trimmed = formatted.trim_matches('"').trim();
            if !trimmed.is_empty() {
                self.tool_source = Some(trimmed.to_owned());
            }
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "tool_source" && !value.trim().is_empty() {
            self.tool_source = Some(value.trim().to_owned());
        }
    }
}

struct EventFieldVisitor {
    explicit_source: Option<String>,
    message: String,
    fields: String,
}

impl EventFieldVisitor {
    fn new() -> Self {
        Self {
            explicit_source: None,
            message: String::new(),
            fields: String::new(),
        }
    }

    fn push_pair(&mut self, name: &str, value: impl std::fmt::Display) {
        if !self.fields.is_empty() {
            self.fields.push_str(", ");
        }
        let _ = write!(self.fields, "{name}={value}");
    }

    fn into_formatted(self) -> (Option<String>, String) {
        let text = match (self.message.is_empty(), self.fields.is_empty()) {
            (false, false) => format!("{} ({})", self.message, self.fields),
            (false, true) => self.message,
            (true, false) => self.fields,
            (true, true) => String::new(),
        };
        (self.explicit_source, text)
    }
}

impl Visit for EventFieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let name = field.name();
        if name == "tool_source" || name == "tool" {
            let formatted = format!("{value:?}");
            let trimmed = formatted.trim_matches('"').trim();
            if !trimmed.is_empty() {
                self.explicit_source = Some(trimmed.to_owned());
            }
            return;
        }
        if name == "message" {
            let _ = write!(self.message, "{value:?}");
        } else {
            self.push_pair(name, format_args!("{value:?}"));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        let name = field.name();
        if name == "tool_source" || name == "tool" {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                self.explicit_source = Some(trimmed.to_owned());
            }
            return;
        }
        if name == "message" {
            self.message.push_str(value);
        } else {
            self.push_pair(name, value);
        }
    }
}

impl Subscriber for FileLogTracingSubscriber {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        let target = metadata.target();
        if target.starts_with("melcora") {
            return *metadata.level() <= Level::DEBUG;
        }
        *metadata.level() <= Level::WARN
    }

    fn new_span(&self, attrs: &span::Attributes<'_>) -> span::Id {
        let raw_id = NEXT_SPAN_ID.fetch_add(1, Ordering::Relaxed);
        let mut visitor = SpanSourceVisitor { tool_source: None };
        attrs.record(&mut visitor);
        if let Some(source) = visitor.tool_source
            && let Ok(mut guard) = self.span_sources.lock()
        {
            guard.insert(raw_id, source);
        }
        span::Id::from_u64(raw_id)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        if !self.enabled(event.metadata()) {
            return;
        }

        let mut visitor = EventFieldVisitor::new();
        event.record(&mut visitor);
        let (explicit_source, text) = visitor.into_formatted();
        if text.is_empty() {
            return;
        }

        let source = explicit_source
            .or_else(current_thread_tool_source)
            .unwrap_or_else(|| {
                resolve_log_source_from_target(event.metadata().target()).to_owned()
            });

        let level = match *event.metadata().level() {
            Level::TRACE => LogLevel::Trace,
            Level::DEBUG => LogLevel::Debug,
            Level::INFO => LogLevel::Information,
            Level::WARN => LogLevel::Warning,
            Level::ERROR => LogLevel::Error,
        };

        self.log_service
            .log_message_with_source(level, source, text, "");
    }

    fn enter(&self, span_id: &span::Id) {
        let id = span_id.into_u64();
        let maybe_source = self
            .span_sources
            .lock()
            .ok()
            .and_then(|guard| guard.get(&id).cloned());
        if let Some(source) = maybe_source {
            ACTIVE_TOOL_SPANS.with(|stack| {
                stack.borrow_mut().push((id, source));
            });
        }
    }

    fn exit(&self, span_id: &span::Id) {
        let id = span_id.into_u64();
        ACTIVE_TOOL_SPANS.with(|stack| {
            let mut borrowed = stack.borrow_mut();
            if let Some(pos) = borrowed.iter().rposition(|(entry_id, _)| *entry_id == id) {
                borrowed.remove(pos);
            }
        });
    }

    fn try_close(&self, span_id: span::Id) -> bool {
        let id = span_id.into_u64();
        if let Ok(mut guard) = self.span_sources.lock() {
            guard.remove(&id);
        }
        true
    }
}

fn current_thread_tool_source() -> Option<String> {
    ACTIVE_TOOL_SPANS.with(|stack| stack.borrow().last().map(|(_, src)| src.clone()))
}

/// Устанавливает глобальный подписчик `tracing`, направляющий события в [`FileLogService`].
pub fn install_tracing_bridge(log_service: &Arc<FileLogService>) {
    let subscriber = FileLogTracingSubscriber {
        log_service: Arc::clone(log_service),
        span_sources: Mutex::new(HashMap::new()),
    };
    let _ = tracing::subscriber::set_global_default(subscriber);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LogEntry;
    use std::sync::Mutex;
    use tempfile::TempDir;

    #[test]
    fn visitor_formats_message_and_structured_fields() {
        let mut visitor = EventFieldVisitor::new();
        visitor.message = "Запуск кодирования".to_string();
        visitor.push_pair("format", "MKV");
        visitor.push_pair("jobs", 3);
        let (src, formatted) = visitor.into_formatted();
        assert!(src.is_none());
        assert_eq!(formatted, "Запуск кодирования (format=MKV, jobs=3)");
    }

    #[test]
    fn bridge_forwards_events_and_inherits_tool_span_source() {
        let dir = TempDir::new().ok();
        assert!(dir.is_some());
        let Some(dir) = dir else {
            return;
        };

        let log_service = Arc::new(FileLogService::new(dir.path().to_path_buf()));
        let seen = Arc::new(Mutex::new(Vec::<LogEntry>::new()));
        let seen_clone = Arc::clone(&seen);
        log_service.subscribe(Arc::new(move |entry| {
            if let Ok(mut guard) = seen_clone.lock() {
                guard.push(entry.clone());
            }
        }));

        let subscriber = FileLogTracingSubscriber {
            log_service: Arc::clone(&log_service),
            span_sources: Mutex::new(HashMap::new()),
        };
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("Системный старт");
            tracing::info!(tool = "Downloader", "Прямая запись загрузчика");
            let span = tool_span("Transcoder");
            let _entered = span.enter();
            tracing::info!("Вложенная операция будущего инструмента");
        });

        let entries = seen.lock().ok();
        let Some(entries) = entries else {
            return;
        };
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].source, "System");
        assert_eq!(entries[1].source, "Downloader");
        assert_eq!(entries[1].message, "Прямая запись загрузчика");
        assert_eq!(entries[2].source, "Transcoder");
    }
}
