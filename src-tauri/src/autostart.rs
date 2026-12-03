// Windows startup registration via HKCU\Software\Microsoft\Windows\CurrentVersion\Run.

#[cfg(windows)]
use winreg::{enums::*, RegKey};

const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_VALUE_NAME: &str = "XiaomiEarbudsDesktop";

#[cfg(windows)]
pub fn is_autostart_enabled() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey(RUN_KEY_PATH) else {
        return false;
    };
    key.get_value::<String, _>(APP_VALUE_NAME).is_ok()
}

#[cfg(not(windows))]
pub fn is_autostart_enabled() -> bool {
    false
}

#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(RUN_KEY_PATH)
        .map_err(|e| format!("Failed to open Run registry key: {e}"))?;

    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Failed to resolve executable path: {e}"))?;
        let cmd = format!("\"{}\" --minimized", exe.display());
        key.set_value(APP_VALUE_NAME, &cmd)
            .map_err(|e| format!("Failed to write startup entry: {e}"))?;
    } else {
        let _ = key.delete_value(APP_VALUE_NAME);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Err("Autostart is only supported on Windows".into())
}
