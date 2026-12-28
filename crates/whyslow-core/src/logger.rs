use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::reporter;

const MAX_IN_MEMORY_ENTRIES: usize = 300;
const MAX_LOG_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Scan,
    Net,
    Spike,
    Action,
    Warn,
    Error,
}

impl LogLevel {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Scan => "SCAN",
            Self::Net => "NET",
            Self::Spike => "SPIKE",
            Self::Action => "ACTION",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp_local: String,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
}

struct LoggerState {
    file_enabled: bool,
    entries: VecDeque<LogEntry>,
    log_path: PathBuf,
}

static LOGGER: OnceLock<Mutex<LoggerState>> = OnceLock::new();

pub fn log_dir_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        if !local_app_data.trim().is_empty() {
            return PathBuf::from(local_app_data).join("why-slow").join("logs");
        }
    }
    std::env::temp_dir().join("why-slow-logs")
}

pub fn log_file_path() -> PathBuf {
    log_dir_path().join("whyslow.log")
}

fn state() -> &'static Mutex<LoggerState> {
    LOGGER.get_or_init(|| {
        Mutex::new(LoggerState {
            file_enabled: true,
            entries: VecDeque::with_capacity(MAX_IN_MEMORY_ENTRIES),
            log_path: log_file_path(),
        })
    })
}

pub fn set_file_logging_enabled(enabled: bool) {
    if let Ok(mut guard) = state().lock() {
        guard.file_enabled = enabled;
    }
}

pub fn log(level: LogLevel, source: &str, message: impl Into<String>) {
    let msg = message.into();
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let entry = LogEntry {
        timestamp_local: ts.clone(),
        level,
        source: source.to_string(),
        message: msg.clone(),
    };

    let file_line = format!("[{ts}] [{}] [{source}] {msg}", level.tag());

    if let Ok(mut guard) = state().lock() {
        if guard.entries.len() >= MAX_IN_MEMORY_ENTRIES {
            guard.entries.pop_front();
        }
        guard.entries.push_back(entry);
        if guard.file_enabled {
            let path = guard.log_path.clone();
            let _ = append_line_with_rotation(&path, &file_line, MAX_LOG_FILE_BYTES);
        }
    }
}

pub fn recent_entries() -> Vec<LogEntry> {
    if let Ok(guard) = state().lock() {
        guard.entries.iter().cloned().collect()
    } else {
        Vec::new()
    }
}

pub fn clear_memory() {
    if let Ok(mut guard) = state().lock() {
        guard.entries.clear();
    }
}

pub fn tail_file(n: usize) -> Vec<String> {
    let path = log_file_path();
    let Ok(content) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    if lines.len() <= n {
        lines
    } else {
        lines[lines.len() - n..].to_vec()
    }
}

pub fn export_anonymized_log(gateway_ip: Option<&str>) -> String {
    let entries = recent_entries();
    if entries.is_empty() {
        return String::from("(no log entries)");
    }
    entries
        .iter()
        .map(|e| {
            let raw = format!(
                "[{}] [{}] [{}] {}",
                e.timestamp_local,
                e.level.tag(),
                e.source,
                e.message
            );
            reporter::redact_sensitive_text(&raw, gateway_ip)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn append_line_with_rotation(path: &Path, line: &str, max_bytes: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= max_bytes {
            let rotated = PathBuf::from(format!("{}.1", path.display()));
            let _ = fs::remove_file(&rotated);
            let _ = fs::rename(path, &rotated);
        }
    }

    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{line}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_log_file_when_exceeding_max_bytes() {
        let dir = std::env::temp_dir().join(format!("whyslow_log_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log_path = dir.join("whyslow.log");
        let rotated_path = dir.join("whyslow.log.1");

        append_line_with_rotation(&log_path, "first line that exceeds limit", 10).unwrap();
        append_line_with_rotation(&log_path, "second line after rotation", 10).unwrap();

        assert!(rotated_path.exists(), "rotated .log.1 must exist");
        assert!(log_path.exists(), "new whyslow.log must exist");
        let current = fs::read_to_string(&log_path).unwrap();
        let old = fs::read_to_string(&rotated_path).unwrap();
        assert!(old.contains("first line"));
        assert!(current.contains("second line"));

        let _ = fs::remove_dir_all(&dir);
    }
}
