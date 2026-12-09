// Official Xiaomi transparent static model image resolver.
//
// Automatically resolves the exact hardware model + colorway using the Xiaomi Fast Connect
// `deviceId` reported by the earbuds (e.g. `01013B02` for White REDMI Buds 8), extracting
// ONLY a single crisp transparent `.webp` render (~20 KB) into `<exe_dir>/resources/models/`.
// Falls back to bundled/local official transparent renders (e.g. `redmi-buds-5-pro-gaming.png`).

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const XIAOMI_FC_CDN: &str =
    "https://cdn.cnbj1.fds.api.mi-img.com/bluetoothencrypt/fast_connect";

#[derive(Debug, Clone, Serialize)]
pub struct ModelMedia {
    /// Crisp official transparent product image URL, if available.
    pub poster: Option<String>,
    /// Matched Xiaomi Fast Connect deviceId, if any.
    pub device_id: Option<String>,
}

impl ModelMedia {
    pub fn default_fallback() -> Self {
        Self {
            poster: None,
            device_id: None,
        }
    }
}

/// Directory storing cached/bundled model images alongside the portable exe
/// (falls back to `%LOCALAPPDATA%\XiaomiEarbuds\models` if exe dir isn't writable).
pub fn models_root_dir() -> PathBuf {
    if !cfg!(debug_assertions) {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let candidate = dir.join("resources").join("models");
                if candidate.exists() || fs::create_dir_all(&candidate).is_ok() {
                    return candidate;
                }
            }
        }
    } else {
        let dev_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("models");
        if dev_dir.exists() || fs::create_dir_all(&dev_dir).is_ok() {
            return dev_dir;
        }
    }
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    let dir = PathBuf::from(base).join("XiaomiEarbuds").join("models");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Default Xiaomi Fast Connect deviceId by model name (used when the earbuds
/// did not report an explicit 8/10-hex deviceId in GET_DEVICE_INFO).
pub fn default_fast_connect_id(model_or_name: &str) -> Option<&'static str> {
    let s = model_or_name.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }

    if s.contains("buds 8 pro") {
        return Some("01013701");
    }
    if s.contains("buds 8 active") || s.contains("buds 8 活力") {
        return Some("01013803");
    }
    if s.contains("buds 8 lite") || s.contains("buds 8 青春") {
        return Some("01013A01");
    }
    if s.contains("buds 8s") {
        return Some("01013E05");
    }
    if s.contains("buds 8") {
        return Some("01013B02");
    }
    if s.contains("buds 7s") {
        return Some("01013305");
    }
    if s.contains("redmi buds 6 pro") && (s.contains("gaming") || s.contains("电竞")) {
        return Some("01011F07");
    }
    if s.contains("redmi buds 6 pro") {
        return Some("01011F06");
    }
    if s.contains("redmi buds 6") && (s.contains("青春") || s.contains("lite")) {
        return Some("01011B04");
    }
    if s.contains("xiaomi buds 6") {
        return Some("01013807");
    }
    if s.contains("xiaomi buds 5 pro") && s.contains("wi-fi") {
        return Some("01013004");
    }
    if s.contains("xiaomi buds 5 pro") {
        return Some("01013102");
    }
    if s.contains("xiaomi buds 5") {
        return Some("01011902");
    }
    if s.contains("xiaomi buds 4 pro") {
        return Some("01011105");
    }
    if s.contains("redmi buds 4") && (s.contains("活力") || s.contains("active")) {
        return Some("01011601");
    }
    if s.contains("openwear stereo pro") || s.contains("开放式耳机 pro") {
        return Some("01013500");
    }
    if s.contains("开放式耳机") {
        return Some("01011807");
    }
    if s.contains("clipbuds") || s.contains("耳夹式") {
        return Some("01013605");
    }
    if s.contains("clip neo") {
        return Some("01013F00");
    }
    if s.contains("buds se") {
        return Some("01011D05");
    }
    if s.contains("air 5") {
        return Some("01013E00");
    }
    if s.contains("air 2 se") {
        return Some("01010100");
    }

    None
}

fn slugify(s: &str) -> String {
    let normalized = s
        .trim()
        .replace("电竞版", " gaming ")
        .replace("电竞", " gaming ")
        .to_lowercase();
    let mut out = String::new();
    let mut last_dash = false;
    for ch in normalized.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

fn model_url(rel_path: &str) -> String {
    format!("http://model.localhost/{}", rel_path.trim_start_matches('/'))
}

/// Downloads Xiaomi's official Fast Connect archive to a temp file and extracts
/// ONLY the single best open-case transparent static image (`fc_<id>.webp`).
fn ensure_fc_poster_downloaded(root: &Path, id: &str) -> Option<String> {
    let target_name = format!("fc_{id}.webp");
    let target_path = root.join(&target_name);
    if target_path.is_file() {
        return Some(target_name);
    }

    let zip_path = root.join(format!("fc_{id}.zip.tmp"));
    let tmp_dir = root.join(format!(".tmp_{id}"));
    let url = format!("{XIAOMI_FC_CDN}/{id}.zip");
    crate::logger::log("models", format!("Fetching official Xiaomi image from {url}"));

    let dl = Command::new("curl.exe")
        .args([
            "-fsSL",
            "--connect-timeout",
            "8",
            "--max-time",
            "25",
            "-o",
            &zip_path.to_string_lossy(),
            &url,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    let ok_dl = dl.map(|s| s.success()).unwrap_or(false) && zip_path.exists();
    if !ok_dl {
        let _ = fs::remove_file(&zip_path);
        return None;
    }

    let _ = fs::create_dir_all(&tmp_dir);
    let candidates = [
        format!("fc_{id}_3000.webp"),
        format!("fc_{id}_2000.webp"),
        format!("fc_{id}_1030.webp"),
        format!("fc_{id}_hs_ok.webp"),
        format!("fc_{id}_box.webp"),
    ];

    let mut extracted = false;
    for cand in &candidates {
        let st = Command::new("tar.exe")
            .args([
                "-xf",
                &zip_path.to_string_lossy(),
                "-C",
                &tmp_dir.to_string_lossy(),
                cand,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        let src = tmp_dir.join(cand);
        if st.map(|s| s.success()).unwrap_or(false) && src.is_file() {
            if fs::copy(&src, &target_path).is_ok() {
                extracted = true;
                break;
            }
        }
    }

    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir_all(&tmp_dir);

    if extracted {
        crate::logger::log("models", format!("Saved official image {}", target_path.display()));
        Some(target_name)
    } else {
        None
    }
}

/// Resolves the single official transparent static image for a connected earbud.
pub fn resolve_model_media(
    model_or_name: &str,
    detected_device_id: Option<&str>,
    allow_download: bool,
) -> ModelMedia {
    let root = models_root_dir();
    let slug = slugify(model_or_name);

    // 1. Hardware-detected deviceId (exact model + colorway) first.
    let mut candidate_ids: Vec<String> = Vec::new();
    if let Some(id) = detected_device_id
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
    {
        candidate_ids.push(id);
    }

    // Check hardware-detected ID first.
    if let Some(id) = candidate_ids.first() {
        let direct = format!("fc_{id}.webp");
        if root.join(&direct).is_file() {
            return ModelMedia {
                poster: Some(model_url(&direct)),
                device_id: Some(id.clone()),
            };
        }
        if allow_download {
            if let Some(fname) = ensure_fc_poster_downloaded(&root, id) {
                return ModelMedia {
                    poster: Some(model_url(&fname)),
                    device_id: Some(id.clone()),
                };
            }
        }
    }

    // 2. Bundled/local official transparent image by model slug (e.g. `redmi-buds-5-pro-gaming.webp`).
    if !slug.is_empty() {
        for ext in ["webp", "png"] {
            let fname = format!("{slug}.{ext}");
            if root.join(&fname).is_file() {
                return ModelMedia {
                    poster: Some(model_url(&fname)),
                    device_id: candidate_ids.first().cloned(),
                };
            }
        }
    }

    // 3. Fallback to model default Fast Connect ID (e.g. REDMI Buds 6 Pro Gaming -> 01011F06).
    if let Some(default_id) = default_fast_connect_id(model_or_name) {
        let id = default_id.to_string();
        if !candidate_ids.iter().any(|c| c == &id) {
            let direct = format!("fc_{id}.webp");
            if root.join(&direct).is_file() {
                return ModelMedia {
                    poster: Some(model_url(&direct)),
                    device_id: Some(id),
                };
            }
            if allow_download {
                if let Some(fname) = ensure_fc_poster_downloaded(&root, &id) {
                    return ModelMedia {
                        poster: Some(model_url(&fname)),
                        device_id: Some(id),
                    };
                }
            }
        }
    }

    ModelMedia::default_fallback()
}

/// Serves a safe relative path under `models_root_dir()` for the custom `model://` URI scheme.
pub fn read_model_file(rel_path: &str) -> Option<(Vec<u8>, &'static str)> {
    read_model_file_in(&models_root_dir(), rel_path)
}

fn read_model_file_in(root: &Path, rel_path: &str) -> Option<(Vec<u8>, &'static str)> {
    let clean = rel_path.trim_start_matches('/');
    if clean.is_empty()
        || clean.contains("..")
        || clean.contains('\\')
        || clean.contains(':')
        || Path::new(clean).is_absolute()
    {
        return None;
    }
    let canon_root = fs::canonicalize(root).ok()?;
    let canon_full = fs::canonicalize(canon_root.join(clean)).ok()?;
    if !canon_full.starts_with(&canon_root) || !canon_full.is_file() {
        return None;
    }
    let bytes = fs::read(&canon_full).ok()?;
    let lower = clean.to_lowercase();
    let mime = if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".png") {
        "image/png"
    } else {
        "application/octet-stream"
    };
    Some((bytes, mime))
}

#[cfg(test)]
mod tests {
    use super::read_model_file_in;
    use std::fs;

    #[test]
    fn rejects_path_traversal_and_absolute_paths() {
        let dir = std::env::temp_dir().join(format!(
            "xiaomi_earbuds_model_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("ok.webp"), b"WEBP").unwrap();

        assert!(read_model_file_in(&dir, "/ok.webp").is_some());
        assert!(read_model_file_in(&dir, "/../ok.webp").is_none());
        assert!(read_model_file_in(&dir, "/C:/Windows/win.ini").is_none());
        assert!(read_model_file_in(&dir, "/..\\Windows\\win.ini").is_none());
        assert!(read_model_file_in(&dir, "/").is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gaming_cn_slug_matches_bundled_webp() {
        assert_eq!(super::slugify("REDMI Buds 6 Pro 电竞版"), "redmi-buds-6-pro-gaming");
        assert_eq!(super::slugify("REDMI Buds 6 Pro Gaming"), "redmi-buds-6-pro-gaming");
    }
}
