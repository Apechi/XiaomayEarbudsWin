// Windows master-volume control through Core Audio.
//
// The popup uses this for the system volume slider/mute button. Each call
// initializes COM on the calling thread and releases it afterwards, so the
// commands can run from Tauri's command threads without shared state.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct VolumeState {
    pub level: f32,
    pub muted: bool,
}

#[cfg(windows)]
fn with_endpoint<T>(
    f: impl FnOnce(
        &windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume,
    ) -> windows::core::Result<T>,
) -> Result<T, String> {
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let initialized = hr.is_ok();

        let outcome = (|| -> Result<T, String> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("audio enumerator: {e}"))?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|e| format!("default audio endpoint: {e}"))?;
            let volume: windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("endpoint volume: {e}"))?;
            f(&volume).map_err(|e| format!("volume: {e}"))
        })();

        if initialized {
            CoUninitialize();
        }
        outcome
    }
}

#[cfg(windows)]
pub fn get() -> Result<VolumeState, String> {
    with_endpoint(|volume| unsafe {
        Ok(VolumeState {
            level: volume.GetMasterVolumeLevelScalar()?.clamp(0.0, 1.0),
            muted: volume.GetMute()?.as_bool(),
        })
    })
}

#[cfg(windows)]
pub fn set_level(level: f32) -> Result<(), String> {
    let level = level.clamp(0.0, 1.0);
    with_endpoint(|volume| unsafe {
        volume.SetMasterVolumeLevelScalar(level, std::ptr::null())
    })
}

#[cfg(windows)]
pub fn set_muted(muted: bool) -> Result<(), String> {
    with_endpoint(|volume| unsafe { volume.SetMute(muted, std::ptr::null()) })
}

#[cfg(not(windows))]
pub fn get() -> Result<VolumeState, String> {
    Err("Windows audio control is only supported on Windows".into())
}

#[cfg(not(windows))]
pub fn set_level(_level: f32) -> Result<(), String> {
    Err("Windows audio control is only supported on Windows".into())
}

#[cfg(not(windows))]
pub fn set_muted(_muted: bool) -> Result<(), String> {
    Err("Windows audio control is only supported on Windows".into())
}
