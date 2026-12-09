// Equalizer APO integration for system-wide convolution reverb (ported from any-listen presets).
//
// Automatically converts & copies IR .wav files into `<apo_dir>\config\ir\{44100,48000}\` so:
// 1. Windows Audio Engine (NT AUTHORITY\LOCAL SERVICE) always has read permission.
// 2. Both 44.1 kHz (Bluetooth A2DP SBC/AAC) and 48 kHz (LDAC/USB) sample rates match cleanly.
// 3. 4-channel true-stereo IRs are cleanly folded to 2-channel stereo for `Channel: L R`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::config::ApoConfig;

const FX_FILENAME: &str = "xiaomibuds_fx.txt";

#[derive(Debug, Clone, Serialize)]
pub struct ReverbPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub file_name: &'static str,
    pub default_main_gain: u32,
    pub default_send_gain: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApoStatus {
    pub installed: bool,
    pub apo_dir: String,
    pub config_writable: bool,
    pub active_device_filter: String,
    pub presets: Vec<ReverbPreset>,
}

/// 13 built-in convolution reverb presets (from any-listen).
pub fn builtin_presets() -> Vec<ReverbPreset> {
    vec![
        ReverbPreset { id: "telephone", label: "Telephone", file_name: "filter-telephone.wav", default_main_gain: 0, default_send_gain: 300 },
        ReverbPreset { id: "s2_r4_bd", label: "Church", file_name: "s2_r4_bd.wav", default_main_gain: 180, default_send_gain: 90 },
        ReverbPreset { id: "bright_hall", label: "Bright Hall", file_name: "bright-hall.wav", default_main_gain: 80, default_send_gain: 240 },
        ReverbPreset { id: "cinema_diningroom", label: "Cinema", file_name: "cinema-diningroom.wav", default_main_gain: 60, default_send_gain: 230 },
        ReverbPreset { id: "dining_living_true_stereo", label: "Restaurant", file_name: "dining-living-true-stereo.wav", default_main_gain: 60, default_send_gain: 180 },
        ReverbPreset { id: "living_bedroom_leveled", label: "Bathroom", file_name: "living-bedroom-leveled.wav", default_main_gain: 60, default_send_gain: 210 },
        ReverbPreset { id: "spreader50_65ms", label: "Room", file_name: "spreader50-65ms.wav", default_main_gain: 100, default_send_gain: 250 },
        ReverbPreset { id: "s3_r1_bd", label: "Stereo", file_name: "s3_r1_bd.wav", default_main_gain: 180, default_send_gain: 80 },
        ReverbPreset { id: "matrix_1", label: "Matrix 1", file_name: "matrix-reverb1.wav", default_main_gain: 150, default_send_gain: 90 },
        ReverbPreset { id: "matrix_2", label: "Matrix 2", file_name: "matrix-reverb2.wav", default_main_gain: 130, default_send_gain: 100 },
        ReverbPreset { id: "cardiod_35_10_spread", label: "Cardioid", file_name: "cardiod-35-10-spread.wav", default_main_gain: 180, default_send_gain: 80 },
        ReverbPreset { id: "tim_omni_35_10_magnetic", label: "Magnetic", file_name: "tim-omni-35-10-magnetic.wav", default_main_gain: 100, default_send_gain: 70 },
        ReverbPreset { id: "feedback_spring", label: "Spring", file_name: "feedback-spring.wav", default_main_gain: 160, default_send_gain: 110 },
    ]
}

/// Detect Equalizer APO installation directory via Windows Registry and common install paths.
pub fn detect_apo_dir() -> Option<String> {
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        for sub in [r"SOFTWARE\EqualizerAPO", r"SOFTWARE\WOW6432Node\EqualizerAPO"] {
            if let Ok(key) = hklm.open_subkey(sub) {
                if let Ok(path) = key.get_value::<String, _>("InstallPath") {
                    if Path::new(&path).join("config").is_dir() {
                        return Some(path);
                    }
                }
            }
        }
    }

    let candidates = [
        r"D:\APP\Equalizer APO",
        r"C:\Program Files\EqualizerAPO",
        r"C:\Program Files (x86)\EqualizerAPO",
    ];
    for c in candidates {
        if Path::new(c).join("config").is_dir() {
            return Some(c.to_string());
        }
    }
    None
}

fn resolve_ir_path(app: &AppHandle, file_name: &str) -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(res_dir) = app.path().resource_dir() {
        candidates.push(res_dir.join("resources").join("ir").join(file_name));
        candidates.push(res_dir.join("ir").join(file_name));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources").join("ir").join(file_name));
        }
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("ir")
            .join(file_name),
    );

    for p in &candidates {
        if p.is_file() {
            return Ok(p.clone());
        }
    }
    Err(format!("IR file not found: {file_name}"))
}

/// Parse a 16-bit PCM WAV into `(sample_rate, original_channels, stereo_frames)`.
fn decode_wav_stereo(bytes: &[u8]) -> Result<(u32, u16, Vec<[f32; 2]>), String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Unsupported WAV header".into());
    }
    let mut pos = 12usize;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut audio_fmt = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body_start = pos + 8;
        let body_end = (body_start + size).min(bytes.len());
        if id == b"fmt " && body_end - body_start >= 16 {
            audio_fmt = u16::from_le_bytes(bytes[body_start..body_start + 2].try_into().unwrap());
            channels = u16::from_le_bytes(bytes[body_start + 2..body_start + 4].try_into().unwrap());
            sample_rate =
                u32::from_le_bytes(bytes[body_start + 4..body_start + 8].try_into().unwrap());
            bits_per_sample =
                u16::from_le_bytes(bytes[body_start + 14..body_start + 16].try_into().unwrap());
        } else if id == b"data" {
            data_slice = Some(&bytes[body_start..body_end]);
        }
        pos = body_start + size + (size & 1);
    }

    if audio_fmt != 1 || bits_per_sample != 16 || channels == 0 || sample_rate == 0 {
        return Err(format!(
            "Unsupported WAV format (fmt={audio_fmt}, bits={bits_per_sample}, ch={channels}, sr={sample_rate})"
        ));
    }
    let data = data_slice.ok_or("WAV missing data chunk")?;
    let ch = channels as usize;
    let frame_bytes = ch * 2;
    let num_frames = data.len() / frame_bytes;
    let mut frames = Vec::with_capacity(num_frames);

    for i in 0..num_frames {
        let base = i * frame_bytes;
        let s = |c: usize| -> f32 {
            let off = base + c * 2;
            i16::from_le_bytes([data[off], data[off + 1]]) as f32 / 32768.0
        };
        let (l, r) = match ch {
            1 => {
                let m = s(0);
                (m, m)
            }
            2 => (s(0), s(1)),
            4 => (0.5 * (s(0) + s(2)), 0.5 * (s(1) + s(3))),
            _ => (s(0), s(1)),
        };
        frames.push([l, r]);
    }
    Ok((sample_rate, channels, frames))
}

/// Linearly resample stereo frames to `target_sr`, apply Chromium Web Audio `ConvolverNode`
/// RMS power normalization (`normalize = true`), and encode as 32-bit IEEE float stereo WAV
/// so quiet reverb tails keep full floating-point precision without quantization noise.
fn encode_wav_stereo_normalized_f32(
    src_sr: u32,
    src_channels: u16,
    frames: &[[f32; 2]],
    target_sr: u32,
) -> Vec<u8> {
    let mut out_frames: Vec<[f32; 2]> = if src_sr == target_sr || frames.is_empty() {
        frames.to_vec()
    } else {
        let ratio = src_sr as f64 / target_sr as f64;
        let out_len = ((frames.len() as f64) / ratio).round().max(1.0) as usize;
        let mut res = Vec::with_capacity(out_len);
        for i in 0..out_len {
            let src_pos = i as f64 * ratio;
            let idx = (src_pos as usize).min(frames.len() - 1);
            let next = (idx + 1).min(frames.len() - 1);
            let frac = (src_pos - idx as f64) as f32;
            let l = frames[idx][0] * (1.0 - frac) + frames[next][0] * frac;
            let r = frames[idx][1] * (1.0 - frac) + frames[next][1] * frac;
            res.push([l, r]);
        }
        res
    };

    // Calibrated W3C Web Audio RMS normalization (slightly lifted from 0.00125 to 0.0022
    // to compensate for linear APO lacking Web Audio's post-convolver DynamicsCompressor,
    // so subtle IRs like Stereo, Magnetic, and Spring remain clearly distinct).
    const GAIN_CALIBRATION: f64 = 0.0022;
    const GAIN_CALIBRATION_SAMPLE_RATE: f64 = 44100.0;
    const MIN_POWER: f64 = 0.000125;

    if !out_frames.is_empty() {
        let mut sum_sq = 0.0f64;
        for [l, r] in &out_frames {
            sum_sq += (*l as f64) * (*l as f64) + (*r as f64) * (*r as f64);
        }
        let mean_sq = sum_sq / (out_frames.len() as f64 * 2.0);
        let rms = mean_sq.sqrt().max(MIN_POWER);
        let mut scale =
            (1.0 / rms) * GAIN_CALIBRATION * (GAIN_CALIBRATION_SAMPLE_RATE / target_sr as f64);
        if src_channels == 4 {
            scale *= 0.5;
        }
        let scale_f32 = scale as f32;
        for f in &mut out_frames {
            f[0] *= scale_f32;
            f[1] *= scale_f32;
        }
    }

    // 32-bit IEEE float stereo WAV (format tag 3, supported natively by Equalizer APO libsndfile).
    let data_bytes = (out_frames.len() * 8) as u32;
    let riff_size = 36 + data_bytes;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    out.extend_from_slice(&2u16.to_le_bytes()); // Stereo
    out.extend_from_slice(&target_sr.to_le_bytes());
    out.extend_from_slice(&(target_sr * 8).to_le_bytes()); // byte rate
    out.extend_from_slice(&8u16.to_le_bytes()); // block align
    out.extend_from_slice(&32u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for [l, r] in out_frames {
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&r.to_le_bytes());
    }
    out
}

/// Ensure RMS-normalized 44.1 kHz and 48 kHz 32-bit float stereo copies exist inside
/// `<config_dir>\ir\v3\{44100,48000}\<target_name>`.
fn prepare_apo_ir_pair(
    config_dir: &Path,
    src_wav: &Path,
    target_name: &str,
    force_overwrite: bool,
) -> Result<(String, String), String> {
    let dir_44 = config_dir.join("ir").join("v3").join("44100");
    let dir_48 = config_dir.join("ir").join("v3").join("48000");
    fs::create_dir_all(&dir_44).map_err(|e| format!("Failed to create ir/v3/44100 dir: {e}"))?;
    fs::create_dir_all(&dir_48).map_err(|e| format!("Failed to create ir/v3/48000 dir: {e}"))?;

    let dest_44 = dir_44.join(target_name);
    let dest_48 = dir_48.join(target_name);

    if force_overwrite || !dest_44.is_file() || !dest_48.is_file() {
        let raw = fs::read(src_wav)
            .map_err(|e| format!("Failed to read IR {}: {e}", src_wav.display()))?;
        match decode_wav_stereo(&raw) {
            Ok((sr, src_ch, frames)) => {
                let wav_44 = encode_wav_stereo_normalized_f32(sr, src_ch, &frames, 44100);
                let wav_48 = encode_wav_stereo_normalized_f32(sr, src_ch, &frames, 48000);
                fs::write(&dest_44, wav_44)
                    .map_err(|e| format!("Failed to write 44.1kHz IR: {e}"))?;
                fs::write(&dest_48, wav_48)
                    .map_err(|e| format!("Failed to write 48kHz IR: {e}"))?;
            }
            Err(_) => {
                fs::write(&dest_44, &raw).map_err(|e| format!("Failed to copy IR: {e}"))?;
                fs::write(&dest_48, &raw).map_err(|e| format!("Failed to copy IR: {e}"))?;
            }
        }
    }

    Ok((
        format!(r"ir\v3\44100\{target_name}"),
        format!(r"ir\v3\48000\{target_name}"),
    ))
}

fn ensure_include_line(config_dir: &Path) -> Result<(), String> {
    let main_cfg = config_dir.join("config.txt");
    let include_line = format!("Include: {FX_FILENAME}");

    let (existing, existed) = match fs::read_to_string(&main_cfg) {
        Ok(content) => (content, true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (String::new(), false),
        Err(e) => {
            return Err(format!(
                "Refusing to overwrite unreadable/non-UTF-8 Equalizer APO config.txt: {e}"
            ));
        }
    };

    // Neutralize Equalizer APO's stock factory sample lines (`Preamp: -6 dB`, `Include: example.txt`)
    // which otherwise permanently cut global volume by -6 dB even when Reverb is turned OFF.
    let mut cleaned_lines: Vec<String> = Vec::new();
    let mut already_included = false;
    let mut modified = false;

    for raw_line in existing.lines() {
        let trimmed = raw_line.trim();
        if trimmed.eq_ignore_ascii_case(&include_line) {
            already_included = true;
            cleaned_lines.push(raw_line.to_string());
        } else if trimmed.eq_ignore_ascii_case("Preamp: -6 dB")
            || trimmed.eq_ignore_ascii_case("Include: example.txt")
        {
            cleaned_lines.push(format!("# Disabled stock APO sample: {trimmed}"));
            modified = true;
        } else {
            cleaned_lines.push(raw_line.to_string());
        }
    }

    if !already_included {
        cleaned_lines.push(include_line);
        modified = true;
    }

    if modified {
        if existed {
            let backup = config_dir.join("config.txt.xiaomi-earbuds.bak");
            if !backup.exists() {
                let _ = fs::copy(&main_cfg, &backup);
            }
        }
        let updated = format!("{}\r\n", cleaned_lines.join("\r\n"));
        fs::write(&main_cfg, updated)
            .map_err(|e| format!("Failed to update Equalizer APO config.txt: {e}"))?;
    }
    Ok(())
}

fn sanitize_device_filter(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "all".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn resolve_device_filter(cfg: &ApoConfig, connected_device_name: Option<&str>) -> String {
    match cfg.device_scope.trim() {
        "" | "auto" => connected_device_name
            .map(sanitize_device_filter)
            .unwrap_or_else(|| "all".to_string()),
        other => sanitize_device_filter(other),
    }
}

pub fn get_status(cfg: &ApoConfig, connected_device_name: Option<&str>) -> ApoStatus {
    let dir = if cfg.apo_dir.is_empty() {
        detect_apo_dir().unwrap_or_default()
    } else {
        cfg.apo_dir.clone()
    };
    let config_dir = Path::new(&dir).join("config");
    let installed = !dir.is_empty() && config_dir.is_dir();
    let config_writable = installed
        && fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(config_dir.join(FX_FILENAME))
            .is_ok();

    ApoStatus {
        installed,
        apo_dir: dir,
        config_writable,
        active_device_filter: resolve_device_filter(cfg, connected_device_name),
        presets: builtin_presets(),
    }
}

/// Apply current APO reverb settings by writing `<apo_dir>\config\xiaomibuds_fx.txt`.
pub fn apply_apo_config(
    app: &AppHandle,
    cfg: &ApoConfig,
    connected_device_name: Option<&str>,
) -> Result<(), String> {
    if cfg.apo_dir.trim().is_empty() {
        return Err("Equalizer APO directory is not configured".into());
    }
    let config_dir = Path::new(cfg.apo_dir.trim()).join("config");
    if !config_dir.is_dir() {
        return Err(format!(
            "Equalizer APO config directory not found: {}",
            config_dir.display()
        ));
    }

    let fx_path = config_dir.join(FX_FILENAME);

    if !cfg.enabled {
        // Do not touch user's config.txt when global FX is disabled.
        if fx_path.exists() {
            fs::write(&fx_path, "# Xiaomi Earbuds Desktop: Global FX disabled\r\n")
                .map_err(|e| format!("Failed to write {FX_FILENAME}: {e}"))?;
        }
        return Ok(());
    }

    ensure_include_line(&config_dir)?;

    let (rel_44, rel_48) = match cfg.preset_id.as_deref() {
        Some("custom") => {
            let p = cfg
                .custom_ir_path
                .as_deref()
                .ok_or("No custom IR .wav file selected")?;
            let pb = PathBuf::from(p);
            if !pb.is_file() {
                return Err(format!("Custom IR file does not exist: {p}"));
            }
            prepare_apo_ir_pair(&config_dir, &pb, "custom_ir.wav", true)?
        }
        Some(id) => {
            let preset = builtin_presets()
                .into_iter()
                .find(|p| p.id == id)
                .ok_or_else(|| format!("Unknown reverb preset: {id}"))?;
            let src = resolve_ir_path(app, preset.file_name)?;
            prepare_apo_ir_pair(&config_dir, &src, preset.file_name, false)?
        }
        None => {
            fs::write(
                &fx_path,
                "# Xiaomi Earbuds Desktop: No reverb preset selected\r\n",
            )
            .map_err(|e| format!("Failed to write {FX_FILENAME}: {e}"))?;
            return Ok(());
        }
    };

    let device_filter = resolve_device_filter(cfg, connected_device_name);
    let raw_main = (cfg.main_gain_pct.min(500) as f32) / 100.0;
    let raw_send = (cfg.send_gain_pct.min(500) as f32) / 100.0;
    // Match any-listen's DynamicsCompressor headroom: preserve exact dry/wet ratio
    // while keeping dry signal at <= 1.0 (0 dB) so it never clips or blasts.
    let norm = raw_main.max(1.0);
    let main_gain = raw_main / norm;
    let send_gain = raw_send / norm;
    let preamp = cfg.preamp_db.clamp(-18.0, 6.0);

    let content = format!(
        "# Generated by Xiaomi Earbuds Desktop\r\n\
         Device: {device_filter}\r\n\
         Copy: DRY_L=L DRY_R=R\r\n\
         Channel: L R\r\n\
         If: sampleRate == 44100\r\n\
         Convolution: {rel_44}\r\n\
         Else:\r\n\
         Convolution: {rel_48}\r\n\
         EndIf:\r\n\
         Channel: all\r\n\
         Copy: L={main_gain:.2}*DRY_L+{send_gain:.2}*L R={main_gain:.2}*DRY_R+{send_gain:.2}*R\r\n\
         Preamp: {preamp:.1} dB\r\n"
    );

    fs::write(&fx_path, content).map_err(|e| format!("Failed to write {FX_FILENAME}: {e}"))?;
    Ok(())
}

/// Open a native Windows file picker for custom `.wav` impulse response files.
#[cfg(windows)]
pub fn pick_wav_file() -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = 'Select Impulse Response (.wav)'
$dlg.Filter = 'WAV Audio (*.wav)|*.wav|All Files (*.*)|*.*'
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.FileName
}
"#;
    let output = Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to open file dialog: {e}"))?;

    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        Ok(None)
    } else {
        Ok(Some(path))
    }
}

#[cfg(not(windows))]
pub fn pick_wav_file() -> Result<Option<String>, String> {
    Ok(None)
}

/// Launch Equalizer APO's DeviceSelector.exe (or legacy Configurator.exe) with UAC elevation.
#[cfg(windows)]
pub fn launch_device_selector(apo_dir: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let base = Path::new(apo_dir.trim());
    let exe = if base.join("DeviceSelector.exe").is_file() {
        base.join("DeviceSelector.exe")
    } else if base.join("Configurator.exe").is_file() {
        base.join("Configurator.exe")
    } else {
        return Err("DeviceSelector.exe not found in Equalizer APO directory".into());
    };

    let escaped = exe.to_string_lossy().replace('\'', "''");
    let escaped_dir = base.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Start-Process -FilePath '{escaped}' -WorkingDirectory '{escaped_dir}' -Verb RunAs"
    );
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to launch DeviceSelector: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_device_selector(_apo_dir: &str) -> Result<(), String> {
    Err("Only supported on Windows".into())
}

/// Download the latest official 64-bit Equalizer APO installer to %TEMP% and launch it.
/// Falls back to opening the official SourceForge page if direct download fails.
#[cfg(windows)]
pub fn download_and_install_apo() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = r#"
$ErrorActionPreference = 'Stop'
$dest = Join-Path $env:TEMP 'EqualizerAPO-Setup.exe'
$url = 'https://sourceforge.net/projects/equalizerapo/files/latest/download'
try {
    Invoke-WebRequest -Uri $url -OutFile $dest -UserAgent 'Wget/1.21' -MaximumRedirection 10
    if ((Get-Item $dest).Length -gt 1000000) {
        Start-Process -FilePath $dest
        Write-Output 'LAUNCHED'
    } else {
        Start-Process 'https://sourceforge.net/projects/equalizerapo/files/'
        Write-Output 'BROWSER'
    }
} catch {
    Start-Process 'https://sourceforge.net/projects/equalizerapo/files/'
    Write-Output 'BROWSER'
}
"#;
    let output = Command::new("powershell")
        .args(["-NoProfile", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to start installer download: {e}"))?;

    let res = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if res.is_empty() { "BROWSER".into() } else { res })
}

#[cfg(not(windows))]
pub fn download_and_install_apo() -> Result<String, String> {
    Err("Only supported on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::{ensure_include_line, sanitize_device_filter};
    use std::fs;

    #[test]
    fn sanitize_strips_control_chars_and_newlines() {
        assert_eq!(
            sanitize_device_filter("Redmi Buds\r\nDevice: all\nVSTPlugin: evil.dll"),
            "Redmi BudsDevice: allVSTPlugin: evil.dll"
        );
        assert_eq!(sanitize_device_filter("  \r\n\t "), "all");
    }

    #[test]
    fn ensure_include_line_preserves_non_utf8_and_backs_up_utf8() {
        let dir = std::env::temp_dir().join(format!(
            "xiaomi_earbuds_apo_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cfg = dir.join("config.txt");
        let raw_non_utf8 = vec![0xFF, 0xFE, 0x41, 0x00];
        fs::write(&cfg, &raw_non_utf8).unwrap();
        assert!(ensure_include_line(&dir).is_err());
        assert_eq!(fs::read(&cfg).unwrap(), raw_non_utf8);

        fs::write(&cfg, "Preamp: -6 dB\r\nInclude: example.txt\r\n").unwrap();
        assert!(ensure_include_line(&dir).is_ok());
        assert!(dir.join("config.txt.xiaomi-earbuds.bak").is_file());
        let updated = fs::read_to_string(&cfg).unwrap();
        assert!(updated.contains("Include: xiaomibuds_fx.txt"));

        let _ = fs::remove_dir_all(&dir);
    }
}
