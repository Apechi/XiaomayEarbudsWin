// Native Windows master volume control via Core Audio (IAudioEndpointVolume).

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct VolumeState {
    pub level: u8,
    pub muted: bool,
}

#[cfg(windows)]
mod imp {
    use super::VolumeState;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    fn with_endpoint_volume<T>(f: impl FnOnce(&IAudioEndpointVolume) -> Result<T, String>) -> Result<T, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();
            let result = (|| {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                        .map_err(|e| format!("Audio enumerator error: {e}"))?;
                let device = enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .map_err(|e| format!("Default audio endpoint error: {e}"))?;
                let vol: IAudioEndpointVolume = device
                    .Activate(CLSCTX_ALL, None)
                    .map_err(|e| format!("Endpoint volume error: {e}"))?;
                f(&vol)
            })();
            if should_uninit {
                CoUninitialize();
            }
            result
        }
    }

    pub fn get_volume() -> Result<VolumeState, String> {
        with_endpoint_volume(|vol| unsafe {
            let scalar = vol
                .GetMasterVolumeLevelScalar()
                .map_err(|e| format!("GetVolume error: {e}"))?;
            let muted = vol
                .GetMute()
                .map_err(|e| format!("GetMute error: {e}"))?
                .as_bool();
            Ok(VolumeState {
                level: (scalar * 100.0).round().clamp(0.0, 100.0) as u8,
                muted,
            })
        })
    }

    pub fn set_volume(level: u8) -> Result<VolumeState, String> {
        let clamped = level.min(100);
        with_endpoint_volume(|vol| unsafe {
            vol.SetMasterVolumeLevelScalar(clamped as f32 / 100.0, std::ptr::null())
                .map_err(|e| format!("SetVolume error: {e}"))?;
            if clamped > 0 {
                let _ = vol.SetMute(false, std::ptr::null());
            }
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            Ok(VolumeState {
                level: clamped,
                muted,
            })
        })
    }

    pub fn toggle_mute() -> Result<VolumeState, String> {
        with_endpoint_volume(|vol| unsafe {
            let current = vol
                .GetMute()
                .map_err(|e| format!("GetMute error: {e}"))?
                .as_bool();
            let next = !current;
            vol.SetMute(next, std::ptr::null())
                .map_err(|e| format!("SetMute error: {e}"))?;
            let scalar = vol.GetMasterVolumeLevelScalar().unwrap_or(0.0);
            Ok(VolumeState {
                level: (scalar * 100.0).round().clamp(0.0, 100.0) as u8,
                muted: next,
            })
        })
    }
}

#[cfg(windows)]
pub use imp::{get_volume, set_volume, toggle_mute};

#[cfg(not(windows))]
pub fn get_volume() -> Result<VolumeState, String> {
    Ok(VolumeState {
        level: 50,
        muted: false,
    })
}

#[cfg(not(windows))]
pub fn set_volume(level: u8) -> Result<VolumeState, String> {
    Ok(VolumeState {
        level: level.min(100),
        muted: false,
    })
}

#[cfg(not(windows))]
pub fn toggle_mute() -> Result<VolumeState, String> {
    Ok(VolumeState {
        level: 50,
        muted: true,
    })
}
