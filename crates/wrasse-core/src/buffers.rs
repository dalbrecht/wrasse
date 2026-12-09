// SPDX-License-Identifier: MIT OR Apache-2.0
//! The log ring buffer and the breadcrumb trail that a report freezes when it starts.
//!
//! Shells forward their logs with `log_line` and every navigation with `screen_changed`; the
//! core keeps only the newest entries so memory stays bounded however long the app runs.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::report::limits;

/// Most log lines kept (spec).
pub const MAX_LOG_LINES: usize = 500;
/// Most log bytes kept, counting each message's UTF-8 length (spec).
pub const MAX_LOG_BYTES: usize = 256 * 1024;
/// Most breadcrumbs kept (spec; the report's `context.breadcrumbs` limit).
pub const MAX_BREADCRUMBS: usize = limits::BREADCRUMBS;

/// A log line's severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Very detailed tracing.
    Trace,
    /// Debugging detail.
    Debug,
    /// Normal operation.
    Info,
    /// Something unexpected that the app recovered from.
    Warn,
    /// A failure.
    Error,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

/// One forwarded log line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    /// Its severity.
    pub level: Level,
    /// Its text, at most [`MAX_LOG_BYTES`] bytes.
    pub message: String,
}

/// The newest log lines: at most [`MAX_LOG_LINES`] lines and [`MAX_LOG_BYTES`] bytes of
/// messages, the oldest evicted first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogBuffer {
    lines: VecDeque<LogLine>,
    bytes: usize,
}

impl LogBuffer {
    /// An empty buffer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a line, evicting the oldest lines until both limits hold. A message longer than
    /// the whole byte budget keeps its first [`MAX_LOG_BYTES`] bytes, cut at a character
    /// boundary.
    ///
    /// # Examples
    /// ```
    /// use wrasse_core::buffers::{Level, LogBuffer};
    /// let mut logs = LogBuffer::new();
    /// logs.push(Level::Info, "loaded forecast");
    /// assert_eq!(logs.render(), "INFO loaded forecast\n");
    /// ```
    pub fn push(&mut self, level: Level, message: &str) {
        let message = truncate_to_bytes(message, MAX_LOG_BYTES).to_owned();
        // The buffer empties before the loop could run forever: a truncated message fits alone.
        while (self.lines.len() >= MAX_LOG_LINES || self.bytes + message.len() > MAX_LOG_BYTES)
            && let Some(evicted) = self.lines.pop_front()
        {
            self.bytes -= evicted.message.len();
        }
        self.bytes += message.len();
        self.lines.push_back(LogLine { level, message });
    }

    /// How many lines the buffer holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether the buffer holds no lines.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The UTF-8 length of the messages held, in bytes.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// A copy of the lines, oldest first, for a report to freeze.
    #[must_use]
    pub fn snapshot(&self) -> Vec<LogLine> {
        self.lines.iter().cloned().collect()
    }

    /// The lines as the plain-text logs attachment: `LEVEL message`, one per line.
    #[must_use]
    pub fn render(&self) -> String {
        render_lines(self.lines.iter())
    }
}

/// Renders log lines as the plain-text logs attachment: `LEVEL message`, one per line.
pub fn render_lines<'line>(lines: impl IntoIterator<Item = &'line LogLine>) -> String {
    lines.into_iter().fold(String::new(), |mut text, line| {
        text.push_str(line.level.label());
        text.push(' ');
        text.push_str(&line.message);
        text.push('\n');
        text
    })
}

/// The newest routes the tester visited, oldest first, at most [`MAX_BREADCRUMBS`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Breadcrumbs {
    routes: VecDeque<String>,
}

impl Breadcrumbs {
    /// An empty trail.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a navigation. An empty route is ignored, a repeat of the newest route is not
    /// recorded twice (shells often re-announce the current screen), and a route longer than
    /// the report's route limit is cut at a character boundary so the report stays valid.
    ///
    /// # Examples
    /// ```
    /// use wrasse_core::buffers::Breadcrumbs;
    /// let mut trail = Breadcrumbs::new();
    /// trail.push("home");
    /// trail.push("trip/abc");
    /// trail.push("trip/abc");
    /// assert_eq!(trail.snapshot(), ["home", "trip/abc"]);
    /// ```
    pub fn push(&mut self, route: &str) {
        let route = truncate_to_chars(route, limits::ROUTE_CHARS);
        if route.is_empty() || self.routes.back().is_some_and(|newest| newest == route) {
            return;
        }
        if self.routes.len() == MAX_BREADCRUMBS {
            self.routes.pop_front();
        }
        self.routes.push_back(route.to_owned());
    }

    /// The newest route, the screen the tester is on.
    #[must_use]
    pub fn current(&self) -> Option<&str> {
        self.routes.back().map(String::as_str)
    }

    /// A copy of the routes, oldest first, for a report to freeze.
    #[must_use]
    pub fn snapshot(&self) -> Vec<String> {
        self.routes.iter().cloned().collect()
    }
}

fn truncate_to_bytes(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}

fn truncate_to_chars(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => text.get(..end).unwrap_or_default(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_evict_oldest_line_when_byte_budget_exceeded() {
        let mut logs = LogBuffer::new();
        let hundred_kb = "x".repeat(100 * 1024);
        logs.push(Level::Info, "first");
        logs.push(Level::Info, &hundred_kb);
        logs.push(Level::Info, &hundred_kb);
        assert_eq!(logs.len(), 3);
        logs.push(Level::Warn, &hundred_kb);
        let kept = logs.snapshot();
        assert_eq!(
            kept.len(),
            2,
            "both the first line and one large line are evicted"
        );
        assert_eq!(logs.bytes(), 200 * 1024);
        assert_eq!(kept.last().map(|line| line.level), Some(Level::Warn));
    }

    #[test]
    fn should_evict_oldest_line_when_line_limit_reached() {
        let mut logs = LogBuffer::new();
        for index in 0..=MAX_LOG_LINES {
            logs.push(Level::Debug, &index.to_string());
        }
        assert_eq!(logs.len(), MAX_LOG_LINES);
        assert_eq!(
            logs.snapshot().first().map(|line| line.message.as_str()),
            Some("1")
        );
    }

    #[test]
    fn should_cut_an_oversized_message_at_a_character_boundary() {
        let mut logs = LogBuffer::new();
        logs.push(Level::Info, "short");
        logs.push(Level::Error, &format!("a{}", "é".repeat(MAX_LOG_BYTES)));
        assert_eq!(logs.len(), 1);
        assert_eq!(logs.bytes(), MAX_LOG_BYTES - 1);
        assert!(!logs.is_empty());
    }

    #[test]
    fn should_render_every_level() {
        let mut logs = LogBuffer::new();
        for level in [
            Level::Trace,
            Level::Debug,
            Level::Info,
            Level::Warn,
            Level::Error,
        ] {
            logs.push(level, "m");
        }
        assert_eq!(logs.render(), "TRACE m\nDEBUG m\nINFO m\nWARN m\nERROR m\n");
        assert!(LogBuffer::new().is_empty());
    }

    #[test]
    fn should_keep_the_newest_twenty_breadcrumbs() {
        let mut trail = Breadcrumbs::new();
        assert_eq!(trail.current(), None);
        for index in 0..25 {
            trail.push(&format!("screen/{index}"));
        }
        let kept = trail.snapshot();
        assert_eq!(kept.len(), MAX_BREADCRUMBS);
        assert_eq!(kept.first().map(String::as_str), Some("screen/5"));
        assert_eq!(trail.current(), Some("screen/24"));
    }

    #[test]
    fn should_ignore_empty_routes_and_cut_long_ones() {
        let mut trail = Breadcrumbs::new();
        trail.push("");
        assert_eq!(trail.current(), None);
        trail.push(&"é".repeat(limits::ROUTE_CHARS + 5));
        assert_eq!(
            trail.current().map(|route| route.chars().count()),
            Some(limits::ROUTE_CHARS)
        );
    }
}
