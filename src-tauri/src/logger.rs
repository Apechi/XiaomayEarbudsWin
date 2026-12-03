// Lightweight in-memory diagnostic ring buffer + one-click export to file.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_LINES: usize = 600;

static LOG_BUF: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();

fn buf() -> &'static Mutex<VecDeque<String>> {
    LOG_BUF.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES)))
}

fn timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn log(category: &str, msg: impl AsRef<str>) {
    let line = format!("[{}][{}] {}", timestamp_secs(), category, msg.as_ref());
    if let Ok(mut guard) = buf().lock() {
        if guard.len() >= MAX_LOG_LINES {
            guard.pop_front();
        }
        guard.push_back(line);
    }
}

pub fn dump_lines() -> Vec<String> {
    buf()
        .lock()
        .map(|g| g.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn export_dir() -> PathBuf {
    if !cfg!(debug_assertions) {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.to_path_buf();
            }
        }
    }
    let base = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("Desktop")
}

pub fn write_diagnostics_file(report: &str) -> Result<String, String> {
    let filename = format!("xiaomibuds-diagnostics-{}.txt", timestamp_secs());
    let path = export_dir().join(filename);
    fs::write(&path, report).map_err(|e| format!("Failed to write diagnostics: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}
