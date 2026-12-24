// Discovery of Xiaomi/Redmi buds over Bluetooth Classic.
//
// Scan: Win32 Bluetooth* API (BluetoothFindFirstDevice) — reads the radio's device
// cache instantly. (WinRT AEP enumeration also works but took 60+s on the test
// machine, so it's not used for scanning.)
//
// Connect: WinRT RfcommDeviceService + StreamSocket (works with unpaired devices).

use serde::Serialize;
use windows::core::Result;

use windows::Devices::Bluetooth::BluetoothCacheMode;
use windows::Devices::Bluetooth::BluetoothDevice;
use windows::Devices::Bluetooth::Rfcomm::{RfcommDeviceService, RfcommServiceId};
use windows::Networking::Sockets::{SocketProtectionLevel, StreamSocket};
use windows::Win32::Devices::Bluetooth::{
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio,
    BluetoothFindNextDevice, BluetoothFindNextRadio, BluetoothFindRadioClose,
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    eAll, IDeviceTopology, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE,
    DEVICE_STATE_ACTIVE, DEVICE_STATE_UNPLUGGED,
};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0, KSPROPERTY_TYPE_GET,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::IO::DeviceIoControl;

use super::wait::{wait_action, wait_op, DEFAULT_TIMEOUT};

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredDevice {
    pub name: String,
    pub address: u64,
    pub connected: bool,
}

pub const XIAOMI_CTRL_SERVICE: windows::core::GUID =
    windows::core::GUID::from_u128(0x0000fd2d_0000_1000_8000_00805f9b34fb);

/// Enumerate Bluetooth Classic devices from the radio cache and return those
/// whose name looks like Xiaomi/Redmi buds.
pub fn scan_buds() -> Result<Vec<DiscoveredDevice>> {
    let mut devices = Vec::new();

    unsafe {
        // Grab the first BT radio; a single radio is the normal case.
        let mut radio = HANDLE::default();
        let radio_params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let radio_find = BluetoothFindFirstRadio(&radio_params, &mut radio)?;
        if radio_find.is_invalid() {
            return Err(windows::core::Error::new(
                windows::core::HRESULT(-1),
                "no Bluetooth radio found",
            ));
        }

        let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: true.into(),
            fReturnRemembered: true.into(),
            fReturnUnknown: true.into(),
            fReturnConnected: true.into(),
            fIssueInquiry: false.into(), // cache only — instant; live inquiry comes later
            cTimeoutMultiplier: 0,
            hRadio: radio,
        };

        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };

        let find = BluetoothFindFirstDevice(&search, &mut info)?;
        if !find.is_invalid() {
            loop {
                let name = utf16_to_string(&info.szName);
                if is_buds_name(&name) {
                    let address = info.Address.Anonymous.ullLong;
                    devices.push(DiscoveredDevice {
                        name,
                        address,
                        connected: info.fConnected.as_bool(),
                    });
                }
                if !BluetoothFindNextDevice(find, &mut info).is_ok() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(find);
        }

        let _ = BluetoothFindRadioClose(radio_find);
    }

    Ok(devices)
}

fn utf16_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn is_buds_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("buds") || n.contains("redmi") || n.contains("xiaomi")
}

/// Open an RFCOMM StreamSocket to the Xiaomi control service (0000fd2d-...).
/// Retries briefly on WSAEADDRINUSE in case the previous session's socket is
/// still being released.
pub fn connect_rfcomm(address: u64) -> Result<StreamSocket> {
    const ADDR_IN_USE: i32 = 0x8007_2740u32 as i32;
    let mut attempt = 0;
    loop {
        match connect_rfcomm_once(address) {
            Ok(s) => return Ok(s),
            Err(e) if e.code().0 == ADDR_IN_USE && attempt < 12 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            Err(e) => return Err(e),
        }
    }
}

fn connect_rfcomm_once(address: u64) -> Result<StreamSocket> {
    let device = wait_op(
        BluetoothDevice::FromBluetoothAddressAsync(address)?,
        DEFAULT_TIMEOUT,
    )?;
    let service_id = RfcommServiceId::FromUuid(XIAOMI_CTRL_SERVICE)?;
    let result = wait_op(
        device.GetRfcommServicesForIdWithCacheModeAsync(&service_id, BluetoothCacheMode::Uncached)?,
        DEFAULT_TIMEOUT,
    )?;
    let services = result.Services()?;
    if services.Size()? == 0 {
        return Err(windows::core::Error::new(
            windows::core::HRESULT(-1),
            "Xiaomi RFCOMM service (0000fd2d-...) not found on device",
        ));
    }
    let service: RfcommDeviceService = services.GetAt(0)?;

    let socket = StreamSocket::new()?;
    let host = service.ConnectionHostName()?;
    let name = service.ConnectionServiceName()?;
    wait_action(
        socket.ConnectWithProtectionLevelAsync(&host, &name, SocketProtectionLevel::PlainSocket)?,
        DEFAULT_TIMEOUT,
    )?;

    Ok(socket)
}

/// Ask the Windows Bluetooth audio driver (`BthA2dp` / `BthHFAud`) to activate
/// A2DP/HFP for the device right away via `KSPROPERTY_ONESHOT_RECONNECT`,
/// instead of waiting on Windows' own 3–5 s activation.
///
/// Ported from Hona-Cao's work in #3 (`7387956`).
pub fn reconnect_bluetooth_audio(address: u64) -> std::result::Result<usize, String> {
    const KSPROPSETID_BTAUDIO: windows::core::GUID =
        windows::core::GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
    const KSPROPERTY_ONESHOT_RECONNECT: u32 = 0;

    let mac_needle = format!("{address:012x}");

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> std::result::Result<usize, String> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;

            let collection = enumerator
                .EnumAudioEndpoints(
                    eAll,
                    DEVICE_STATE(DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATE_ACTIVE.0),
                )
                .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;

            let count = collection
                .GetCount()
                .map_err(|e| format!("GetCount failed: {e}"))?;

            let mut seen_adapters = std::collections::HashSet::<String>::new();
            let mut triggered = 0usize;

            for i in 0..count {
                let Ok(endpoint) = collection.Item(i) else {
                    continue;
                };
                let Ok(topology) = endpoint.Activate::<IDeviceTopology>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(conn_count) = topology.GetConnectorCount() else {
                    continue;
                };
                for c in 0..conn_count {
                    let Ok(connector) = topology.GetConnector(c) else {
                        continue;
                    };
                    let Ok(adapter_id_pwstr) = connector.GetDeviceIdConnectedTo() else {
                        continue;
                    };
                    let adapter_id = adapter_id_pwstr.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(adapter_id_pwstr.0 as *const std::ffi::c_void));

                    if adapter_id.is_empty() {
                        continue;
                    }
                    let lower = adapter_id.to_lowercase();
                    if !lower.contains(&mac_needle) || !seen_adapters.insert(lower.clone()) {
                        continue;
                    }

                    let wide: Vec<u16> = adapter_id
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let Ok(adapter_dev) =
                        enumerator.GetDevice(windows::core::PCWSTR(wide.as_ptr()))
                    else {
                        continue;
                    };
                    let Ok(ks_ctrl) = adapter_dev.Activate::<IKsControl>(CLSCTX_ALL, None) else {
                        continue;
                    };

                    let mut prop = KSIDENTIFIER {
                        Anonymous: KSIDENTIFIER_0 {
                            Anonymous: KSIDENTIFIER_0_0 {
                                Set: KSPROPSETID_BTAUDIO,
                                Id: KSPROPERTY_ONESHOT_RECONNECT,
                                Flags: KSPROPERTY_TYPE_GET,
                            },
                        },
                    };
                    let mut bytes_returned = 0u32;
                    if ks_ctrl
                        .KsProperty(
                            &mut prop,
                            std::mem::size_of::<KSIDENTIFIER>() as u32,
                            std::ptr::null_mut(),
                            0,
                            &mut bytes_returned,
                        )
                        .is_ok()
                    {
                        triggered += 1;
                    }
                }
            }

            Ok(triggered)
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

/// Disconnect a Bluetooth Classic device at the radio level via
/// `IOCTL_BTH_DISCONNECT_DEVICE`: drops ACL/A2DP/HFP/RFCOMM links while keeping
/// the device paired and its audio services enabled.
///
/// Ported from Hona-Cao's work in #3 (`7387956`).
pub fn disconnect_bluetooth_device(address: u64) -> std::result::Result<(), String> {
    const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x0041_000C;

    unsafe {
        let mut radio = HANDLE::default();
        let radio_params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let radio_find = BluetoothFindFirstRadio(&radio_params, &mut radio)
            .map_err(|e| format!("BluetoothFindFirstRadio failed: {e}"))?;
        if radio_find.is_invalid() {
            return Err("no Bluetooth radio found".to_string());
        }

        let mut disconnected = false;
        let mut last_err: Option<String> = None;

        loop {
            let mut bytes_returned: u32 = 0;
            let res = DeviceIoControl(
                radio,
                IOCTL_BTH_DISCONNECT_DEVICE,
                Some(&address as *const u64 as *const std::ffi::c_void),
                std::mem::size_of::<u64>() as u32,
                None,
                0,
                Some(&mut bytes_returned),
                None,
            );
            let _ = CloseHandle(radio);

            match res {
                Ok(()) => {
                    disconnected = true;
                    break;
                }
                Err(e) => last_err = Some(e.to_string()),
            }

            radio = HANDLE::default();
            if BluetoothFindNextRadio(radio_find, &mut radio).is_err() {
                break;
            }
        }

        let _ = BluetoothFindRadioClose(radio_find);

        if disconnected {
            Ok(())
        } else {
            Err(last_err.unwrap_or_else(|| "Bluetooth disconnect failed".to_string()))
        }
    }
}
