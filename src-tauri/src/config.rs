// Persisted app config: last connected device, app preferences, and Equalizer APO FX settings.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastDevice {
    pub address: u64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ApoConfig {
    /// Installation directory of Equalizer APO (e.g. D:\APP\Equalizer APO).
    pub apo_dir: String,
    /// Master switch for global convolution reverb.
    pub enabled: bool,
    /// Active preset id (e.g. "s2_r4_bd", "matrix_1", or "custom").
    pub preset_id: Option<String>,
    /// Optional user-imported custom .wav impulse response path.
    pub custom_ir_path: Option<String>,
    /// Dry signal gain in percentage (0..=500, matches any-listen 180%).
    pub main_gain_pct: u32,
    /// Wet convolution gain in percentage (0..=500, matches any-listen 80%).
    pub send_gain_pct: u32,
    /// Safety preamp in dB (-12.0..=6.0) to prevent clipping.
    pub preamp_db: f32,
    /// Device filter: "auto" (currently connected buds), "all", or custom substring.
    pub device_scope: String,
}

impl Default for ApoConfig {
    fn default() -> Self {
        Self {
            apo_dir: crate::apo::detect_apo_dir().unwrap_or_default(),
            enabled: false,
            preset_id: None,
            custom_ir_path: None,
            main_gain_pct: 180,
            send_gain_pct: 80,
            preamp_db: 0.0,
            device_scope: "auto".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub last_device: Option<LastDevice>,
    pub language: String, // "en" | "zh"
    pub start_minimized: bool,
    pub auto_connect: bool,
    pub show_popup: bool,
    pub apo: ApoConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            last_device: None,
            language: "en".to_string(),
            start_minimized: false,
            auto_connect: true,
            show_popup: true,
            apo: ApoConfig::default(),
        }
    }
}

pub fn config_path() -> PathBuf {
    // Portable mode in release builds: store config.json alongside the executable
    // when the directory is writable; fall back to %APPDATA% otherwise.
    if !cfg!(debug_assertions) {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let portable = dir.join("config.json");
                let probe = dir.join(".write_probe");
                if portable.exists() || fs::write(&probe, b"").is_ok() {
                    let _ = fs::remove_file(&probe);
                    return portable;
                }
            }
        }
    }
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("xiaomibuds-desktop.json")
}

pub fn load_config() -> AppConfig {
    let Ok(text) = fs::read_to_string(config_path()) else {
        return AppConfig::default();
    };
    if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&text) {
        if cfg.apo.apo_dir.is_empty() {
            if let Some(dir) = crate::apo::detect_apo_dir() {
                cfg.apo.apo_dir = dir;
            }
        }
        return cfg;
    }
    // Backward compatibility with legacy LastDevice-only JSON.
    if let Ok(last) = serde_json::from_str::<LastDevice>(&text) {
        return AppConfig {
            last_device: Some(last),
            ..AppConfig::default()
        };
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) {
    if let Ok(text) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(config_path(), text);
    }
}

pub fn load_last_device() -> Option<LastDevice> {
    load_config().last_device
}

pub fn save_last_device(device: &LastDevice) {
    let mut cfg = load_config();
    cfg.last_device = Some(device.clone());
    save_config(&cfg);
}
