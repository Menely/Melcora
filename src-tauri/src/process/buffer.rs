//! Ограниченный буфер «хвоста» вывода процесса и маскирование секретов в логах.

use std::fmt::Write;
use url::Url;

/// Максимальный объём накапливаемого вывода в байтах на каждый поток (256 КБ).
pub const MAX_CAPTURED_BYTES: usize = 256 * 1024;

/// Максимальная длина фрагмента вывода, попадающего в журнал ошибок.
const MAX_LOGGED_ERROR_LENGTH: usize = 8000;

/// Опции командной строки, значения которых скрываются при записи в журнал.
const SENSITIVE_FLAGS: &[&str] = &[
    "--password",
    "-p",
    "--username",
    "-u",
    "--netrc",
    "--netrc-location",
    "--video-password",
    "--ap-mso",
    "--client-certificate-password",
    "--cookies",
    "--cookies-from-browser",
];

/// Накопитель вывода процесса со скользящим окном «хвоста» для экономии ОЗУ.
#[derive(Debug)]
pub struct OutputBuffer {
    enabled: bool,
    buffer: String,
    total_bytes: usize,
    truncated: bool,
}

impl OutputBuffer {
    /// Создаёт новый буфер; при `enabled == false` накопление в памяти отключено.
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            buffer: String::new(),
            total_bytes: 0,
            truncated: false,
        }
    }

    /// Возвращает `true`, если часть начала вывода была отброшена из-за превышения лимита.
    #[must_use]
    pub const fn is_truncated(&self) -> bool {
        self.truncated
    }

    /// Добавляет очередную строку в буфер, сдвигая окно при переполнении.
    pub fn push_line(&mut self, line: &str) {
        if !self.enabled {
            return;
        }

        let line_with_nl = line.len().saturating_add(1);
        self.total_bytes = self.total_bytes.saturating_add(line_with_nl);

        if self.total_bytes > MAX_CAPTURED_BYTES {
            self.truncated = true;
        }

        let tail_slice = if line.len() > MAX_CAPTURED_BYTES {
            let keep_len = MAX_CAPTURED_BYTES / 4;
            let start = floor_char_boundary(line, line.len().saturating_sub(keep_len));
            self.truncated = true;
            &line[start..]
        } else {
            line
        };

        let needed = tail_slice.len().saturating_add(1);
        let free = MAX_CAPTURED_BYTES.saturating_sub(self.buffer.len());
        if needed > free {
            let excess = needed.saturating_sub(free);
            let target_drop = excess.saturating_add(MAX_CAPTURED_BYTES / 4);
            let drop_until = ceil_char_boundary(&self.buffer, target_drop.min(self.buffer.len()));
            self.buffer.drain(..drop_until);
            self.truncated = true;
        }

        self.buffer.push_str(tail_slice);
        self.buffer.push('\n');
    }

    /// Формирует итоговый текст буфера с пометкой об усечении при необходимости.
    #[must_use]
    pub fn finish(self) -> String {
        if !self.truncated {
            return self.buffer;
        }

        format!(
            "... [{} байт вывода, показаны последние] ...\n{}",
            self.total_bytes, self.buffer
        )
    }
}

/// Маскирует значения секретных опций и query-строки URL перед записью аргументов в лог.
#[must_use]
pub fn redact_arguments(arguments: &[String]) -> String {
    if arguments.is_empty() {
        return "(без аргументов)".to_owned();
    }

    let mut result = String::new();
    for (idx, arg) in arguments.iter().enumerate() {
        if idx > 0 {
            result.push(' ');
        }

        let prev_sensitive = idx > 0 && is_sensitive_flag(&arguments[idx - 1]);
        if prev_sensitive {
            result.push_str("***");
        } else {
            result.push_str(&redact_url(arg));
        }
    }

    result
}

/// Усекает слишком длинный текст ошибки для записи в журнал, сохраняя начало и конец.
#[must_use]
pub fn truncate_for_log(text: &str) -> String {
    if text.len() <= MAX_LOGGED_ERROR_LENGTH {
        return text.to_owned();
    }

    let half = MAX_LOGGED_ERROR_LENGTH / 2;
    let head_end = floor_char_boundary(text, half);
    let tail_start = ceil_char_boundary(text, text.len().saturating_sub(half));

    let mut out = String::with_capacity(MAX_LOGGED_ERROR_LENGTH + 64);
    out.push_str(&text[..head_end]);
    let omitted = text
        .len()
        .saturating_sub(head_end + (text.len() - tail_start));
    let _ = write!(out, "\n... [{omitted} байт пропущено] ...\n");
    out.push_str(&text[tail_start..]);
    out
}

fn is_sensitive_flag(flag: &str) -> bool {
    SENSITIVE_FLAGS
        .iter()
        .any(|sensitive| sensitive.eq_ignore_ascii_case(flag))
}

/// Удаляет userinfo, query и fragment URL перед журналированием.
#[must_use]
pub fn redact_url(arg: &str) -> String {
    let lower_prefix = arg.as_bytes().get(..8).unwrap_or_default();
    let is_http = arg
        .as_bytes()
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"http://"))
        || lower_prefix.eq_ignore_ascii_case(b"https://");

    if !is_http {
        return arg.to_owned();
    }

    let Ok(parsed) = Url::parse(arg) else {
        return "<url>".to_owned();
    };

    let host = parsed.host_str().unwrap_or("");
    format!("{}://{}{}", parsed.scheme(), host, parsed.path())
}

/// Маскирует URL внутри произвольной диагностики внешнего инструмента.
#[must_use]
pub fn redact_urls(text: &str) -> String {
    use std::sync::OnceLock;
    static URL_PATTERN: OnceLock<Option<regex::Regex>> = OnceLock::new();
    let Some(pattern) =
        URL_PATTERN.get_or_init(|| regex::Regex::new(r#"(?i)https?://[^\s<>\"']+"#).ok())
    else {
        return "[Диагностика скрыта: маскирование URL недоступно]".to_owned();
    };
    pattern
        .replace_all(text, |captures: &regex::Captures<'_>| {
            redact_url(&captures[0])
        })
        .into_owned()
}

fn floor_char_boundary(s: &str, mut index: usize) -> usize {
    if index >= s.len() {
        return s.len();
    }
    while index > 0 && !s.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn ceil_char_boundary(s: &str, mut index: usize) -> usize {
    if index >= s.len() {
        return s.len();
    }
    while index < s.len() && !s.is_char_boundary(index) {
        index += 1;
    }
    index
}
