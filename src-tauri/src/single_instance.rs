// Single-instance guard for Windows using a named Mutex + named Wake Event.
// If another instance is already running in the tray, launching the exe again
// signals the existing instance to show & focus its main window, then exits.

#[cfg(windows)]
mod imp {
    use tauri::AppHandle;
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject,
        EVENT_MODIFY_STATE, INFINITE,
    };

    struct SendHandle(usize);

    pub struct InstanceGuard {
        _mutex: SendHandle,
        wake_event: Option<SendHandle>,
    }

    /// Returns `Some(guard)` if we are the primary instance.
    /// Returns `None` if an existing instance was detected and signaled to wake up.
    pub fn acquire_or_wake() -> Option<InstanceGuard> {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\XiaomiEarbudsDesktop_SingleInstance"))
                .ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                if let Ok(ev) = OpenEventW(
                    EVENT_MODIFY_STATE,
                    false,
                    w!("Local\\XiaomiEarbudsDesktop_WakeEvent"),
                ) {
                    let _ = SetEvent(ev);
                }
                return None;
            }
            let wake_event = CreateEventW(
                None,
                false,
                false,
                w!("Local\\XiaomiEarbudsDesktop_WakeEvent"),
            )
            .ok()
            .map(|h| SendHandle(h.0 as usize));

            Some(InstanceGuard {
                _mutex: SendHandle(mutex.0 as usize),
                wake_event,
            })
        }
    }

    pub fn start_wake_listener(guard: &InstanceGuard, app: AppHandle) {
        let Some(ev) = &guard.wake_event else {
            return;
        };
        let raw = ev.0;
        std::thread::spawn(move || loop {
            let handle = HANDLE(raw as *mut core::ffi::c_void);
            unsafe {
                WaitForSingleObject(handle, INFINITE);
            }
            let app_clone = app.clone();
            let _ = app.run_on_main_thread(move || {
                crate::show_main_window_internal(&app_clone);
            });
        });
    }
}

#[cfg(windows)]
pub use imp::{acquire_or_wake, start_wake_listener, InstanceGuard};

#[cfg(not(windows))]
pub struct InstanceGuard;
#[cfg(not(windows))]
pub fn acquire_or_wake() -> Option<InstanceGuard> {
    Some(InstanceGuard)
}
#[cfg(not(windows))]
pub fn start_wake_listener(_guard: &InstanceGuard, _app: tauri::AppHandle) {}
