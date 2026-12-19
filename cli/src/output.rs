//! Human and machine facing output.
//!
//! Rules from `DESIGN.md` section 7.11.5: diagnostics always go to stderr,
//! machine-readable results go to stdout as a single compact JSON line, and
//! audio data is never written to stdout.

use serde_json::Value;
use std::io::{IsTerminal, Write};

pub const PROTOCOL: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "error" => Some(LogLevel::Error),
            "warn" | "warning" => Some(LogLevel::Warn),
            "info" => Some(LogLevel::Info),
            "debug" => Some(LogLevel::Debug),
            "trace" => Some(LogLevel::Trace),
            _ => None,
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            LogLevel::Error => 0,
            LogLevel::Warn => 1,
            LogLevel::Info => 2,
            LogLevel::Debug => 3,
            LogLevel::Trace => 4,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Reporter {
    pub quiet: bool,
    pub json: bool,
    pub level: LogLevel,
}

impl Reporter {
    pub fn new(quiet: bool, json: bool, level: LogLevel) -> Self {
        Self { quiet, json, level }
    }

    pub fn info(&self, message: impl AsRef<str>) {
        if !self.quiet && self.level.rank() >= LogLevel::Info.rank() {
            eprintln!("{}", message.as_ref());
        }
    }

    pub fn warn(&self, message: impl AsRef<str>) {
        if !self.quiet && self.level.rank() >= LogLevel::Warn.rank() {
            eprintln!("warning: {}", message.as_ref());
        }
    }

    pub fn debug(&self, message: impl AsRef<str>) {
        if self.level.rank() >= LogLevel::Debug.rank() {
            eprintln!("debug: {}", message.as_ref());
        }
    }

    /// Terminal progress line. Silently does nothing when stderr is not a
    /// terminal or output is quiet, so logs stay clean in CI.
    pub fn progress(&self, label: &str, done: u64, total: Option<u64>) {
        if self.quiet || !std::io::stderr().is_terminal() {
            return;
        }
        let line = match total {
            Some(total) if total > 0 => format!(
                "  {label}: {:.1}% ({:.1} / {:.1} MiB)",
                (done as f64 / total as f64) * 100.0,
                done as f64 / 1_048_576.0,
                total as f64 / 1_048_576.0
            ),
            _ => format!("  {label}: {:.1} MiB", done as f64 / 1_048_576.0),
        };
        let mut stderr = std::io::stderr();
        let _ = write!(stderr, "\r{line}\x1b[K");
        let _ = stderr.flush();
    }

    pub fn progress_done(&self) {
        if self.quiet || !std::io::stderr().is_terminal() {
            return;
        }
        let _ = write!(std::io::stderr(), "\r\x1b[K");
    }
}

/// Print one compact JSON line on stdout.
pub fn emit_json(value: &Value) {
    println!("{}", serde_json::to_string(value).unwrap_or_else(|_| "{}".into()));
}

/// Emit a machine-readable error envelope. Failures go to stderr so a caller can
/// treat stdout as results only and still decode the structured error.
pub fn emit_json_error(value: &Value) {
    let mut stderr = std::io::stderr();
    let _ = writeln!(
        stderr,
        "{}",
        serde_json::to_string(value).unwrap_or_else(|_| "{}".into())
    );
}

/// Attach the protocol marker shared by every machine-readable response.
pub fn with_protocol(mut value: Value) -> Value {
    if let Value::Object(map) = &mut value {
        map.insert("protocol".into(), Value::from(PROTOCOL));
    }
    value
}
