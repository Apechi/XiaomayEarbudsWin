pub mod apo;
pub mod autostart;
pub mod bt;
pub mod config;
pub mod logger;
mod manager;
pub mod model_assets;
pub mod single_instance;
pub mod volume;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use manager::{ConnState, ConnectionManager};
use serde::{Deserialize, Serialize};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Size, State,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use bt::protocol::AncMode;

pub struct AppState {
    pub manager: ConnectionManager,
    pub config: Mutex<config::AppConfig>,
    pub connected_device_name: Mutex<Option<String>>,
    pub connected_device_addr: Mutex<Option<u64>>,
    pub manual_disconnect_addr: Mutex<Option<u64>>,
    pub manual_disconnect_off_ticks: Mutex<u32>,
    pub connecting_in_progress: AtomicBool,
    pub popup_shown_for_session: AtomicBool,
    pub popup_pinned: AtomicBool,
    pub popup_seq: AtomicU64,
    pub last_tray_menu_key: Mutex<(String, bool, Option<u8>)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppSettingsPayload {
    pub app_version: String,
    pub language: String,
    pub auto_start: bool,
    pub start_minimized: bool,
    pub auto_connect: bool,
    pub show_popup: bool,
    pub apo: config::ApoConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateAppSettingsInput {
    pub language: String,
    pub auto_start: bool,
    pub start_minimized: bool,
    pub auto_connect: bool,
    pub show_popup: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FlyoutPayload {
    pub language: String,
    pub name: String,
    pub model: Option<String>,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    pub left_charging: bool,
    pub right_charging: bool,
    pub case_charging: bool,
    pub anc_mode: Option<u8>,
    pub connected: bool,
    pub volume: u8,
    pub muted: bool,
    pub reverb_enabled: bool,
    pub reverb_preset_id: Option<String>,
    pub poster: Option<String>,
    pub mode: String, // "auto" | "hover" | "pinned"
    pub seq: u64,
}

fn build_flyout_payload(app: &AppHandle, mode: &str, preview_if_disconnected: bool) -> FlyoutPayload {
    let st = app.state::<AppState>();
    let seq = st.popup_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let conn = st.manager.state();
    let vol = volume::get_volume().unwrap_or(volume::VolumeState {
        level: 50,
        muted: false,
    });
    let (language, apo_cfg) = st
        .config
        .lock()
        .map(|c| (c.language.clone(), c.apo.clone()))
        .unwrap_or_else(|_| ("en".to_string(), config::ApoConfig::default()));

    if conn.authenticated {
        let dev_name = st
            .connected_device_name
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .or_else(|| conn.model.clone())
            .unwrap_or_else(|| "Xiaomi Earbuds".to_string());
        let model_key = conn.model.as_deref().unwrap_or(dev_name.as_str());
        let poster = model_assets::resolve_model_media(
            model_key,
            conn.state.device_id.as_deref(),
            false,
        )
        .poster;
        FlyoutPayload {
            language,
            name: dev_name,
            model: conn.model,
            left: conn.state.battery.left,
            right: conn.state.battery.right,
            case: conn.state.battery.case,
            left_charging: conn.state.battery.left_charging,
            right_charging: conn.state.battery.right_charging,
            case_charging: conn.state.battery.case_charging,
            anc_mode: conn.state.anc_mode,
            connected: true,
            volume: vol.level,
            muted: vol.muted,
            reverb_enabled: apo_cfg.enabled,
            reverb_preset_id: apo_cfg.preset_id,
            poster,
            mode: mode.to_string(),
            seq,
        }
    } else if preview_if_disconnected {
        let poster = model_assets::resolve_model_media("REDMI Buds 8", None, false).poster;
        FlyoutPayload {
            language,
            name: "REDMI Buds 8".to_string(),
            model: Some("REDMI Buds 8".to_string()),
            left: Some(90),
            right: Some(85),
            case: Some(72),
            left_charging: false,
            right_charging: false,
            case_charging: true,
            anc_mode: Some(1),
            connected: false,
            volume: vol.level,
            muted: vol.muted,
            reverb_enabled: apo_cfg.enabled,
            reverb_preset_id: apo_cfg.preset_id,
            poster,
            mode: mode.to_string(),
            seq,
        }
    } else {
        FlyoutPayload {
            language,
            name: String::new(),
            model: None,
            left: None,
            right: None,
            case: None,
            left_charging: false,
            right_charging: false,
            case_charging: false,
            anc_mode: None,
            connected: false,
            volume: vol.level,
            muted: vol.muted,
            reverb_enabled: apo_cfg.enabled,
            reverb_preset_id: apo_cfg.preset_id,
            poster: None,
            mode: mode.to_string(),
            seq,
        }
    }
}

fn connect_internal(app: &AppHandle, address: u64, name: String) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let event_app = app.clone();
    let name_for_save = name.clone();

    state
        .manager
        .connect(address, &name, move |event| {
            let st = event_app.state::<AppState>();
            match &event {
                bt::session::SessionEvent::Connected => {
                    let conn = st.manager.state();
                    let model = conn.model.unwrap_or_else(|| name_for_save.clone());
                    let poster = model_assets::resolve_model_media(
                        &model,
                        conn.state.device_id.as_deref(),
                        false,
                    )
                    .poster;
                    let _ = event_app.emit(
                        "buds-model",
                        serde_json::json!({ "model": model, "poster": poster }),
                    );
                }
                bt::session::SessionEvent::Authenticated => {
                    let conn = st.manager.state();
                    let model = conn.model.unwrap_or_else(|| name_for_save.clone());
                    let poster = model_assets::resolve_model_media(
                        &model,
                        conn.state.device_id.as_deref(),
                        false,
                    )
                    .poster;
                    let _ = event_app.emit(
                        "buds-model",
                        serde_json::json!({ "model": model, "poster": poster }),
                    );
                    let last_dev = config::LastDevice {
                        address,
                        name: name_for_save.clone(),
                    };
                    if let Ok(mut cfg) = st.config.lock() {
                        cfg.last_device = Some(last_dev.clone());
                        config::save_config(&cfg);
                    } else {
                        config::save_last_device(&last_dev);
                    }
                    if let Ok(mut dev) = st.connected_device_name.lock() {
                        *dev = Some(name_for_save.clone());
                    }
                    if let Ok(mut dev_addr) = st.connected_device_addr.lock() {
                        *dev_addr = Some(address);
                    }
                    if let Ok(mut manual) = st.manual_disconnect_addr.lock() {
                        if *manual == Some(address) {
                            *manual = None;
                        }
                    }
                    if let Ok(mut ticks) = st.manual_disconnect_off_ticks.lock() {
                        *ticks = 0;
                    }
                    st.popup_shown_for_session.store(false, Ordering::SeqCst);

                    if let Ok(cfg) = st.config.lock() {
                        if cfg.apo.enabled && cfg.apo.device_scope == "auto" {
                            let _ = apo::apply_apo_config(
                                &event_app,
                                &cfg.apo,
                                Some(name_for_save.as_str()),
                            );
                        }
                    }
                }
                bt::session::SessionEvent::StateUpdated { .. } => {
                    let show_popup = st.config.lock().map(|c| c.show_popup).unwrap_or(true);
                    if show_popup && !st.popup_shown_for_session.swap(true, Ordering::SeqCst) {
                        let payload = build_flyout_payload(&event_app, "auto", false);
                        let popup_app = event_app.clone();
                        let _ = event_app.run_on_main_thread(move || {
                            let _ = show_flyout_window(&popup_app, payload, false);
                        });
                    }
                }
                bt::session::SessionEvent::Disconnected { .. } => {
                    if let Ok(mut dev) = st.connected_device_name.lock() {
                        *dev = None;
                    }
                    if let Ok(mut dev_addr) = st.connected_device_addr.lock() {
                        *dev_addr = None;
                    }
                    st.popup_shown_for_session.store(false, Ordering::SeqCst);
                }
            }
            update_tray_battery(&event_app, &event);
            refresh_tray_menu(&event_app);
            let _ = event_app.emit("buds-event", event);
        })
}

/// Anchor the Win11 Quick Flyout strictly to the bottom-right corner above the taskbar,
/// clamped within the primary monitor's work area across all DPI scales.
fn position_flyout_bottom_right(win: &WebviewWindow, logical_w: f64, logical_h: f64) {
    let Ok(Some(monitor)) = win.primary_monitor() else {
        return;
    };
    let scale = monitor.scale_factor();
    let work = monitor.work_area();
    let work_left = work.position.x;
    let work_top = work.position.y;
    let work_right = work_left + work.size.width as i32;
    let work_bottom = work_top + work.size.height as i32;

    let actual_size = win.outer_size().unwrap_or_else(|_| {
        PhysicalSize::new((logical_w * scale) as u32, (logical_h * scale) as u32)
    });
    let w = (actual_size.width as i32).max((logical_w * scale).round() as i32);
    let h = (actual_size.height as i32).max((logical_h * scale).round() as i32);
    let margin = (12.0 * scale).round() as i32;

    let min_x = work_left + margin;
    let max_x = (work_right - w - margin).max(min_x);
    let min_y = work_top + margin;
    let max_y = (work_bottom - h - margin).max(min_y);

    let x = max_x.clamp(min_x, max_x);
    let y = max_y.clamp(min_y, max_y);
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

fn show_flyout_window(
    app: &AppHandle,
    payload: FlyoutPayload,
    focus: bool,
) -> Result<(), String> {
    const FLYOUT_W: f64 = 328.0;
    const FLYOUT_H: f64 = 258.0;

    let st = app.state::<AppState>();
    st.popup_pinned
        .store(payload.mode == "pinned", Ordering::SeqCst);

    let win = if let Some(existing) = app.get_webview_window("popup") {
        existing
    } else {
        WebviewWindowBuilder::new(app, "popup", WebviewUrl::App("popup.html".into()))
            .title("Xiaomi Earbuds")
            .inner_size(FLYOUT_W, FLYOUT_H)
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .build()
            .map_err(|e| format!("Failed to create flyout window: {e}"))?
    };

    let _ = win.set_size(Size::Logical(LogicalSize::new(FLYOUT_W, FLYOUT_H)));
    position_flyout_bottom_right(&win, FLYOUT_W, FLYOUT_H);

    // Explicitly bring to top layer above taskbar and other windows.
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    position_flyout_bottom_right(&win, FLYOUT_W, FLYOUT_H);

    if focus {
        let _ = win.set_focus();
    }
    let _ = win.emit("popup-data", &payload);

    let app_clone = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if let Some(w) = app_clone.get_webview_window("popup") {
            let _ = w.emit("popup-data", &payload);
        }
    });
    Ok(())
}

#[tauri::command]
fn scan_buds(
    state: State<AppState>,
    live_inquiry: Option<bool>,
) -> Result<Vec<manager::DiscoveredBuds>, String> {
    state.manager.scan_with_inquiry(live_inquiry.unwrap_or(false))
}

#[tauri::command]
fn connect_buds(
    app: AppHandle,
    state: State<AppState>,
    address: u64,
    name: String,
    is_xiaomi: Option<bool>,
) -> Result<(), String> {
    struct ConnectingGuard<'a>(&'a AtomicBool);
    impl Drop for ConnectingGuard<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    state.connecting_in_progress.store(true, Ordering::SeqCst);
    let _guard = ConnectingGuard(&state.connecting_in_progress);

    if let Ok(mut manual) = state.manual_disconnect_addr.lock() {
        *manual = None;
    }

    // Attempt in-app pairing & A2DP audio activation if needed.
    if let Err(e) = bt::discovery::pair_and_connect_audio(address) {
        logger::log("connect", format!("pair_and_connect_audio note: {e}"));
    }

    let xiaomi = is_xiaomi.unwrap_or_else(|| bt::discovery::is_xiaomi_name(&name));
    if !xiaomi {
        // Actively trigger Windows A2DP/HFP audio reconnection immediately.
        if let Err(e) = bt::discovery::reconnect_bluetooth_audio(address) {
            logger::log("audio", format!("reconnect_bluetooth_audio note: {e}"));
        }
        // Generic Bluetooth audio device: audio profile activated, update APO scope if auto.
        if let Ok(mut dev) = state.connected_device_name.lock() {
            *dev = Some(name.clone());
        }
        if let Ok(cfg) = state.config.lock() {
            if cfg.apo.enabled && cfg.apo.device_scope == "auto" {
                let _ = apo::apply_apo_config(&app, &cfg.apo, Some(name.as_str()));
            }
        }
        logger::log("connect", format!("Generic audio device connected: {name}"));
        return Ok(());
    }

    // Actively trigger Windows A2DP/HFP audio reconnection in parallel with RFCOMM
    // so Windows activates the audio output immediately instead of waiting 3-5s.
    std::thread::spawn(move || {
        if let Err(e) = bt::discovery::reconnect_bluetooth_audio(address) {
            logger::log("audio", format!("reconnect_bluetooth_audio note: {e}"));
        }
    });

    match connect_internal(&app, address, name) {
        Ok(true) => Ok(()),
        Ok(false) => {
            let s = state.manager.state();
            let _ = app.emit(
                "buds-event",
                bt::session::SessionEvent::StateUpdated { state: s.state },
            );
            Ok(())
        }
        Err(e) => Err(e),
    }
}

#[tauri::command]
fn export_diagnostics(state: State<AppState>) -> Result<String, String> {
    let mut lines = Vec::new();
    lines.push("=== Xiaomi Earbuds Desktop Diagnostics ===".to_string());
    lines.push(format!("Config path: {}", config::config_path().display()));

    let cfg = state.config.lock().unwrap().clone();
    let dev = state.connected_device_name.lock().unwrap().clone();
    let apo_status = apo::get_status(&cfg.apo, dev.as_deref());
    lines.push(format!(
        "APO: installed={} writable={} dir='{}' filter='{}' enabled={} preset={:?}",
        apo_status.installed,
        apo_status.config_writable,
        apo_status.apo_dir,
        apo_status.active_device_filter,
        cfg.apo.enabled,
        cfg.apo.preset_id
    ));
    lines.push(String::new());

    lines.push("=== Bluetooth Audio Devices ===".to_string());
    match bt::discovery::scan_devices(false) {
        Ok(devices) => {
            if devices.is_empty() {
                lines.push("<none found>".to_string());
            }
            for d in devices {
                lines.push(format!(
                    "- name='{}' addr={:012X} connected={} paired={} xiaomi={} cod=0x{:06X}",
                    d.name, d.address, d.connected, d.paired, d.is_xiaomi, d.cod
                ));
                if d.is_xiaomi || d.connected {
                    let svcs = bt::discovery::probe_all_rfcomm_services(d.address);
                    for s in svcs {
                        lines.push(format!("    RFCOMM: {s}"));
                    }
                }
            }
        }
        Err(e) => lines.push(format!("scan error: {e}")),
    }

    lines.push(String::new());
    lines.push("=== Runtime Log ===".to_string());
    lines.extend(logger::dump_lines());

    let report = lines.join("\r\n");
    logger::write_diagnostics_file(&report)
}

#[tauri::command]
async fn disconnect_buds(state: State<'_, AppState>) -> Result<(), String> {
    let active_addr = state
        .connected_device_addr
        .lock()
        .ok()
        .and_then(|g| *g)
        .or_else(|| {
            state
                .config
                .lock()
                .ok()
                .and_then(|c| c.last_device.as_ref().map(|d| d.address))
        });
    if let Some(addr) = active_addr {
        if let Ok(mut manual) = state.manual_disconnect_addr.lock() {
            *manual = Some(addr);
        }
        if let Ok(mut ticks) = state.manual_disconnect_off_ticks.lock() {
            *ticks = 0;
        }
        logger::log(
            "connect",
            format!("Manual disconnect requested for {:012X}; suppressing auto-reconnect", addr),
        );
    }
    let res = state.manager.disconnect();
    if let Some(addr) = active_addr {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            // Brief grace period so the RFCOMM StreamSocket closes cleanly first.
            std::thread::sleep(std::time::Duration::from_millis(150));
            if let Err(e) = bt::discovery::disconnect_bluetooth_device(addr) {
                logger::log(
                    "disconnect",
                    format!("Windows Bluetooth disconnect note for {addr:012X}: {e}"),
                );
            }
        })
        .await;
    }
    res
}

#[tauri::command]
fn set_anc(state: State<AppState>, mode: u8) -> Result<(), String> {
    let mode = AncMode::from_u8(mode).ok_or("invalid ANC mode")?;
    state.manager.set_anc(mode)
}

#[tauri::command]
fn set_eq_preset(state: State<AppState>, preset: u8) -> Result<(), String> {
    state.manager.set_eq_preset(preset)
}

#[tauri::command]
fn set_eq_curve(state: State<AppState>, bands: Vec<i8>) -> Result<(), String> {
    if bands.len() != 10 {
        return Err("expected 10 EQ bands".into());
    }
    let mut arr = [0i8; 10];
    arr.copy_from_slice(&bands);
    state.manager.set_eq_curve(arr)
}

#[tauri::command]
fn set_gesture(state: State<AppState>, interaction: u8, left: bool, value: u8) -> Result<(), String> {
    state.manager.set_gesture(interaction, left, value)
}

#[tauri::command]
fn set_bool_config(state: State<AppState>, config_id: u8, value: bool) -> Result<(), String> {
    state.manager.set_bool_config(config_id, value)
}

#[tauri::command]
fn set_ear_detection(state: State<AppState>, enabled: bool) -> Result<(), String> {
    state.manager.set_ear_detection(enabled)
}

#[tauri::command]
fn find_earbuds(state: State<AppState>, start: bool, target: u8) -> Result<(), String> {
    state.manager.find_earbuds(start, target)
}

#[tauri::command]
fn set_strength(state: State<AppState>, target: u8, mode: u8) -> Result<(), String> {
    state.manager.set_strength(target, mode)
}

#[tauri::command]
fn connection_state(state: State<AppState>) -> ConnState {
    state.manager.state()
}

#[tauri::command]
fn get_volume() -> Result<volume::VolumeState, String> {
    volume::get_volume()
}

#[tauri::command]
fn set_volume(level: u8) -> Result<volume::VolumeState, String> {
    volume::set_volume(level)
}

#[tauri::command]
fn toggle_mute() -> Result<volume::VolumeState, String> {
    volume::toggle_mute()
}

#[tauri::command]
fn toggle_reverb(app: AppHandle, state: State<AppState>) -> Result<config::ApoConfig, String> {
    let dev = state.connected_device_name.lock().ok().and_then(|g| g.clone());
    let mut candidate = {
        let cfg = state.config.lock().unwrap();
        cfg.apo.clone()
    };
    candidate.enabled = !candidate.enabled;
    if candidate.enabled && candidate.preset_id.is_none() {
        candidate.preset_id = Some("s2_r4_bd".to_string());
    }
    // Apply before mutating or saving state so failures never leave state out of sync.
    apo::apply_apo_config(&app, &candidate, dev.as_deref())?;
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.apo = candidate.clone();
        config::save_config(&cfg);
    }
    let _ = app.emit("apo-updated", &candidate);
    Ok(candidate)
}

#[tauri::command]
fn get_app_settings(state: State<AppState>) -> AppSettingsPayload {
    let cfg = state.config.lock().unwrap().clone();
    AppSettingsPayload {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        language: cfg.language,
        auto_start: autostart::is_autostart_enabled(),
        start_minimized: cfg.start_minimized,
        auto_connect: cfg.auto_connect,
        show_popup: cfg.show_popup,
        apo: cfg.apo,
    }
}

#[tauri::command]
fn update_app_settings(
    app: AppHandle,
    state: State<AppState>,
    input: UpdateAppSettingsInput,
) -> Result<AppSettingsPayload, String> {
    autostart::set_autostart(input.auto_start)?;
    let lang = if input.language == "zh" { "zh" } else { "en" }.to_string();
    let payload = {
        let mut cfg = state.config.lock().unwrap();
        cfg.language = lang.clone();
        cfg.start_minimized = input.start_minimized;
        cfg.auto_connect = input.auto_connect;
        cfg.show_popup = input.show_popup;
        config::save_config(&cfg);
        AppSettingsPayload {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            language: cfg.language.clone(),
            auto_start: autostart::is_autostart_enabled(),
            start_minimized: cfg.start_minimized,
            auto_connect: cfg.auto_connect,
            show_popup: cfg.show_popup,
            apo: cfg.apo.clone(),
        }
    };
    refresh_tray_menu(&app);
    if let Some(tray) = app.tray_by_id("main-tray") {
        let conn = state.manager.state();
        if conn.authenticated {
            update_tray_battery(
                &app,
                &bt::session::SessionEvent::StateUpdated { state: conn.state },
            );
        } else {
            let _ = tray.set_tooltip(Some(if lang == "zh" {
                "小米耳机"
            } else {
                "Xiaomi Earbuds"
            }));
        }
    }
    let _ = app.emit("lang-updated", &lang);
    Ok(payload)
}

#[tauri::command]
fn get_apo_status(state: State<AppState>) -> apo::ApoStatus {
    let cfg = state.config.lock().unwrap().clone();
    let dev = state.connected_device_name.lock().unwrap().clone();
    apo::get_status(&cfg.apo, dev.as_deref())
}

#[tauri::command]
fn update_apo_config(
    app: AppHandle,
    state: State<AppState>,
    apo_cfg: config::ApoConfig,
) -> Result<apo::ApoStatus, String> {
    let dev = state.connected_device_name.lock().unwrap().clone();
    apo::apply_apo_config(&app, &apo_cfg, dev.as_deref())?;
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.apo = apo_cfg.clone();
        config::save_config(&cfg);
    }
    let _ = app.emit("apo-updated", &apo_cfg);
    Ok(apo::get_status(&apo_cfg, dev.as_deref()))
}

#[tauri::command]
fn pick_custom_ir() -> Result<Option<String>, String> {
    apo::pick_wav_file()
}

#[tauri::command]
fn redetect_apo(state: State<AppState>) -> apo::ApoStatus {
    let dev = state.connected_device_name.lock().unwrap().clone();
    let mut cfg = state.config.lock().unwrap();
    if let Some(dir) = apo::detect_apo_dir() {
        cfg.apo.apo_dir = dir;
        config::save_config(&cfg);
    }
    apo::get_status(&cfg.apo, dev.as_deref())
}

#[tauri::command]
fn open_apo_device_selector(state: State<AppState>) -> Result<(), String> {
    let dir = {
        let cfg = state.config.lock().unwrap();
        if cfg.apo.apo_dir.trim().is_empty() {
            apo::detect_apo_dir().unwrap_or_default()
        } else {
            cfg.apo.apo_dir.clone()
        }
    };
    apo::launch_device_selector(&dir)
}

#[tauri::command]
fn install_apo() -> Result<String, String> {
    apo::download_and_install_apo()
}

#[tauri::command]
async fn get_model_media(
    state: State<'_, AppState>,
    model: String,
) -> Result<model_assets::ModelMedia, String> {
    let detected_id = state.manager.state().state.device_id.clone();
    let media = tauri::async_runtime::spawn_blocking(move || {
        model_assets::resolve_model_media(&model, detected_id.as_deref(), true)
    })
    .await
    .unwrap_or_else(|_| model_assets::ModelMedia::default_fallback());
    Ok(media)
}

#[tauri::command]
fn get_popup_payload(app: AppHandle) -> FlyoutPayload {
    let mode = if app.state::<AppState>().popup_pinned.load(Ordering::SeqCst) {
        "pinned"
    } else {
        "auto"
    };
    build_flyout_payload(&app, mode, false)
}

#[tauri::command]
fn show_popup_now(app: AppHandle) -> Result<(), String> {
    let payload = build_flyout_payload(&app, "auto", true);
    show_flyout_window(&app, payload, false)
}

#[tauri::command]
fn hide_popup(app: AppHandle) {
    app.state::<AppState>()
        .popup_pinned
        .store(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("popup") {
        let _ = w.hide();
    }
}

pub fn show_main_window_internal(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    if let Some(p) = app.get_webview_window("popup") {
        let _ = p.hide();
    }
}

#[tauri::command]
fn show_main_window(app: AppHandle) {
    show_main_window_internal(&app);
}

fn update_tray_battery(app: &AppHandle, event: &bt::session::SessionEvent) {
    use bt::session::SessionEvent;

    let zh = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| c.language == "zh")
        .unwrap_or(false);

    let tooltip = match event {
        SessionEvent::StateUpdated { state } => {
            let fmt = |v: Option<u8>, ch: bool| -> String {
                match v {
                    Some(p) => {
                        if ch {
                            format!("{p}% ⚡")
                        } else {
                            format!("{p}%")
                        }
                    }
                    None => "–".to_string(),
                }
            };
            let b = &state.battery;
            if zh {
                format!(
                    "小米耳机\n左耳 {} · 右耳 {} · 充电盒 {}",
                    fmt(b.left, b.left_charging),
                    fmt(b.right, b.right_charging),
                    fmt(b.case, b.case_charging)
                )
            } else {
                format!(
                    "Xiaomi Earbuds\nL {} · R {} · Case {}",
                    fmt(b.left, b.left_charging),
                    fmt(b.right, b.right_charging),
                    fmt(b.case, b.case_charging)
                )
            }
        }
        SessionEvent::Disconnected { .. } => {
            if zh {
                "小米耳机".to_string()
            } else {
                "Xiaomi Earbuds".to_string()
            }
        }
        _ => return,
    };
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_tooltip(Some(tooltip.as_str()));
    }
}

/// Only auto-connect when Windows Bluetooth reports the earbuds as connected,
/// avoiding phantom RFCOMM-only connections when A2DP audio isn't connected.
fn start_auto_connect_watcher(app: AppHandle) {
    loop {
        let st = app.state::<AppState>();
        let enabled = st.config.lock().map(|c| c.auto_connect).unwrap_or(true);
        let manual_busy = st.connecting_in_progress.load(Ordering::SeqCst);
        if enabled && !manual_busy && !st.manager.is_active() {
            if let Ok(devices) = st.manager.scan() {
                if let Ok(mut manual) = st.manual_disconnect_addr.lock() {
                    if let Some(addr) = *manual {
                        let still_bt = devices.iter().any(|d| d.address == addr && d.connected);
                        if let Ok(mut ticks) = st.manual_disconnect_off_ticks.lock() {
                            if still_bt {
                                *ticks = 0;
                            } else {
                                *ticks = ticks.saturating_add(1);
                                // Require >= 3 consecutive disconnected polls (~15s) before
                                // re-enabling auto-connect, so brief BT flickers never bounce back.
                                if *ticks >= 3 {
                                    *manual = None;
                                    *ticks = 0;
                                }
                            }
                        }
                    }
                }
                let suppressed = st.manual_disconnect_addr.lock().ok().and_then(|g| *g);
                if let Some(target) = devices
                    .into_iter()
                    .find(|d| d.is_xiaomi && d.connected && Some(d.address) != suppressed)
                {
                    let _ = connect_internal(&app, target.address, target.name);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

fn build_tray_menu(
    app: &AppHandle,
    lang: &str,
    connected: bool,
    anc_mode: Option<u8>,
) -> tauri::Result<Menu<tauri::Wry>> {
    let zh = lang == "zh";
    let show = MenuItem::with_id(app, "show", if zh { "打开主界面" } else { "Open" }, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", if zh { "退出" } else { "Quit" }, true, None::<&str>)?;

    if !connected {
        let sep = PredefinedMenuItem::separator(app)?;
        return Menu::with_items(app, &[&show, &sep, &quit]);
    }

    let sep1 = PredefinedMenuItem::separator(app)?;
    let anc_on = CheckMenuItem::with_id(
        app,
        "anc-1",
        if zh { "降噪模式" } else { "Noise Cancellation" },
        true,
        anc_mode == Some(1),
        None::<&str>,
    )?;
    let anc_trans = CheckMenuItem::with_id(
        app,
        "anc-2",
        if zh { "通透模式" } else { "Transparency" },
        true,
        anc_mode == Some(2),
        None::<&str>,
    )?;
    let anc_off = CheckMenuItem::with_id(
        app,
        "anc-0",
        if zh { "关闭降噪" } else { "ANC Off" },
        true,
        anc_mode == Some(0),
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let open_fx = MenuItem::with_id(
        app,
        "open-fx",
        if zh { "全局混响" } else { "Global Reverb" },
        true,
        None::<&str>,
    )?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    Menu::with_items(
        app,
        &[
            &show, &sep1, &anc_on, &anc_trans, &anc_off, &sep2, &open_fx, &sep3, &quit,
        ],
    )
}

fn refresh_tray_menu(app: &AppHandle) {
    let st = app.state::<AppState>();
    let lang = st
        .config
        .lock()
        .map(|c| c.language.clone())
        .unwrap_or_else(|_| "en".to_string());
    let conn = st.manager.state();
    let key = (lang.clone(), conn.authenticated, conn.state.anc_mode);
    if let Ok(mut prev) = st.last_tray_menu_key.lock() {
        if *prev == key {
            return;
        }
        *prev = key;
    }
    if let Some(tray) = app.tray_by_id("main-tray") {
        if let Ok(menu) = build_tray_menu(app, &lang, conn.authenticated, conn.state.anc_mode) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

fn handle_tray_menu_event(app: &AppHandle, id: &str) {
    let set_anc_if_changed = |mode: AncMode| {
        let manager = &app.state::<AppState>().manager;
        if manager.state().state.anc_mode == Some(mode as u8) {
            return;
        }
        let _ = manager.set_anc(mode);
    };
    match id {
        "show" => {
            show_main_window_internal(app);
        }
        "anc-0" => set_anc_if_changed(AncMode::Off),
        "anc-1" => set_anc_if_changed(AncMode::NoiseCancelling),
        "anc-2" => set_anc_if_changed(AncMode::Transparency),
        "open-fx" => {
            show_main_window_internal(app);
            let _ = app.emit("navigate-page", "global-fx");
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

fn setup_tray(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    let menu = build_tray_menu(app, lang, false, None)?;

    TrayIconBuilder::with_id("main-tray")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip(if lang == "zh" { "小米耳机" } else { "Xiaomi Earbuds" })
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            handle_tray_menu_event(app, event.id.as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            let app = tray.app_handle();
            let st = app.state::<AppState>();
            match event {
                // Hide flyout only on Right-Down if actually visible, so Windows TrackPopupMenu
                // triggered on Right-Up is never cancelled by a spurious focus/window hide.
                TrayIconEvent::Click {
                    button: MouseButton::Right,
                    button_state: MouseButtonState::Down,
                    ..
                } => {
                    st.popup_pinned.store(false, Ordering::SeqCst);
                    if let Some(w) = app.get_webview_window("popup") {
                        if w.is_visible().unwrap_or(false) {
                            let _ = w.hide();
                        }
                    }
                }
                // Left-click: toggle quick menu on top.
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => {
                    let visible = app
                        .get_webview_window("popup")
                        .and_then(|w| w.is_visible().ok())
                        .unwrap_or(false);
                    if visible && st.popup_pinned.load(Ordering::SeqCst) {
                        st.popup_pinned.store(false, Ordering::SeqCst);
                        if let Some(w) = app.get_webview_window("popup") {
                            let _ = w.hide();
                        }
                    } else {
                        let payload = build_flyout_payload(app, "pinned", false);
                        let _ = show_flyout_window(app, payload, true);
                    }
                }
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                    }
                    if let Some(p) = app.get_webview_window("popup") {
                        let _ = p.hide();
                    }
                }
                _ => {}
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let Some(instance_guard) = single_instance::acquire_or_wake() else {
        // Another instance is already running and has been signaled to show its window.
        return;
    };

    let initial_cfg = config::load_config();
    let launched_minimized = std::env::args().any(|a| a == "--minimized");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            manager: ConnectionManager::new(),
            config: Mutex::new(initial_cfg.clone()),
            connected_device_name: Mutex::new(None),
            connected_device_addr: Mutex::new(None),
            manual_disconnect_addr: Mutex::new(None),
            manual_disconnect_off_ticks: Mutex::new(0),
            connecting_in_progress: AtomicBool::new(false),
            popup_shown_for_session: AtomicBool::new(false),
            popup_pinned: AtomicBool::new(false),
            popup_seq: AtomicU64::new(0),
            last_tray_menu_key: Mutex::new((initial_cfg.language.clone(), false, None)),
        })
        .setup(move |app| {
            single_instance::start_wake_listener(&instance_guard, app.handle().clone());
            // Keep the mutex guard alive for the lifetime of the app.
            std::mem::forget(instance_guard);

            setup_tray(app.handle(), &initial_cfg.language)?;

            if !launched_minimized && !initial_cfg.start_minimized {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                }
            }

            if initial_cfg.apo.enabled && !initial_cfg.apo.apo_dir.is_empty() {
                let _ = apo::apply_apo_config(app.handle(), &initial_cfg.apo, None);
            }

            let handle = app.handle().clone();
            std::thread::spawn(move || start_auto_connect_watcher(handle));
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let _ = window.hide();
                api.prevent_close();
            }
            tauri::WindowEvent::Focused(false) if window.label() == "popup" => {
                let st = window.app_handle().state::<AppState>();
                if st.popup_pinned.swap(false, Ordering::SeqCst) {
                    let _ = window.hide();
                }
            }
            _ => {}
        })
        .register_uri_scheme_protocol("model", |_ctx, req| {
            let path = req.uri().path();
            if let Some((bytes, mime)) = model_assets::read_model_file(path) {
                tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Cache-Control", "public, max-age=31536000")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(bytes)
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
            } else {
                tauri::http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
            }
        })
        .invoke_handler(tauri::generate_handler![
            scan_buds,
            connect_buds,
            disconnect_buds,
            set_anc,
            set_eq_preset,
            set_eq_curve,
            set_gesture,
            set_bool_config,
            set_ear_detection,
            find_earbuds,
            set_strength,
            connection_state,
            get_volume,
            set_volume,
            toggle_mute,
            toggle_reverb,
            get_app_settings,
            update_app_settings,
            get_apo_status,
            update_apo_config,
            pick_custom_ir,
            redetect_apo,
            open_apo_device_selector,
            install_apo,
            get_model_media,
            get_popup_payload,
            show_popup_now,
            hide_popup,
            show_main_window,
            export_diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
