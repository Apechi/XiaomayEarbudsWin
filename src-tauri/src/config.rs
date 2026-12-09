// Persisted app config: last connected device, for auto-reconnect on startup.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastDevice {
    pub address: u64,
    pub name: String,
}

fn base_dir() -> PathBuf {
    std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

pub fn config_path() -> PathBuf {
    base_dir().join("xiaomibuds-desktop.json")
}

pub fn crash_log_path() -> PathBuf {
    base_dir().join("xiaomibuds-desktop-crash.log")
}

pub fn load_last_device() -> Option<LastDevice> {
    let text = fs::read_to_string(config_path()).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_last_device(device: &LastDevice) {
    let Ok(text) = serde_json::to_string_pretty(device) else {
        return;
    };
    // Write-then-rename so a crash mid-write cannot leave a corrupt config
    // (which would silently lose auto-reconnect).
    let path = config_path();
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, text).is_ok() && fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}
