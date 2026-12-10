// Discovery, pairing, audio-profile activation, and RFCOMM transport over Bluetooth Classic.

use serde::Serialize;
use windows::core::{Error, GUID, HRESULT, Result};

use windows::Devices::Bluetooth::Rfcomm::RfcommDeviceService;
use windows::Devices::Bluetooth::{
    BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice,
};
use windows::Devices::Enumeration::{
    DeviceInformationCustomPairing, DevicePairingKinds, DevicePairingRequestedEventArgs,
};
use windows::Foundation::TypedEventHandler;
use windows::Networking::Sockets::{SocketProtectionLevel, StreamSocket};
use windows::Win32::Devices::Bluetooth::{
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio,
    BluetoothFindNextDevice, BluetoothFindNextRadio, BluetoothFindRadioClose,
    BluetoothSetServiceState, BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    BLUETOOTH_FIND_RADIO_PARAMS, BLUETOOTH_SERVICE_ENABLE,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    eAll, DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_UNPLUGGED, IDeviceTopology,
    IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0, KSPROPERTY_TYPE_GET,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::IO::DeviceIoControl;

use crate::logger;

use super::wait::{wait_action, wait_op, DEFAULT_TIMEOUT};

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredDevice {
    pub name: String,
    pub address: u64,
    pub connected: bool,
    pub paired: bool,
    pub is_xiaomi: bool,
    pub cod: u32,
}

/// Candidate RFCOMM control UUIDs used across Xiaomi / Redmi Buds generations.
pub const XIAOMI_CTRL_UUIDS: &[(&str, GUID)] = &[
    (
        "xiaomi-fd2d",
        GUID::from_u128(0x0000fd2d_0000_1000_8000_00805f9b34fb),
    ),
    (
        "spp-1101",
        GUID::from_u128(0x00001101_0000_1000_8000_00805f9b34fb),
    ),
    (
        "xiaomi-af00",
        GUID::from_u128(0x0000af00_0000_1000_8000_00805f9b34fb),
    ),
];

const A2DP_SINK_UUID: GUID = GUID::from_u128(0x0000110b_0000_1000_8000_00805f9b34fb);
const HFP_UUID: GUID = GUID::from_u128(0x0000111e_0000_1000_8000_00805f9b34fb);

pub fn scan_buds() -> Result<Vec<DiscoveredDevice>> {
    scan_devices(false)
}

/// Enumerate Bluetooth audio devices (Xiaomi/Redmi + other brands).
/// When `live_inquiry` is true, performs an active ~3.8s Bluetooth inquiry
/// to discover nearby unpaired earbuds in pairing mode.
pub fn scan_devices(live_inquiry: bool) -> Result<Vec<DiscoveredDevice>> {
    let mut devices = Vec::new();

    unsafe {
        let mut radio = HANDLE::default();
        let radio_params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let radio_find = BluetoothFindFirstRadio(&radio_params, &mut radio)?;
        if radio_find.is_invalid() {
            return Err(Error::new(HRESULT(-1), "no Bluetooth radio found"));
        }

        let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: true.into(),
            fReturnRemembered: true.into(),
            fReturnUnknown: true.into(),
            fReturnConnected: true.into(),
            fIssueInquiry: live_inquiry.into(),
            cTimeoutMultiplier: if live_inquiry { 3 } else { 0 },
            hRadio: radio,
        };

        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };

        if let Ok(find) = BluetoothFindFirstDevice(&search, &mut info) {
            if !find.is_invalid() {
                loop {
                    let name = utf16_to_string(&info.szName);
                    let cod = info.ulClassofDevice;
                    let major = (cod >> 8) & 0x1F;
                    // Exclude phones (0x02) and computers/tablets (0x01) even if named "Xiaomi ...".
                    let is_phone_or_pc = major == 0x01 || major == 0x02;
                    let is_xiaomi = !is_phone_or_pc && is_xiaomi_name(&name);
                    if !name.is_empty()
                        && !is_phone_or_pc
                        && (is_xiaomi || is_audio_cod(cod) || is_known_audio_name(&name))
                    {
                        devices.push(DiscoveredDevice {
                            name,
                            address: info.Address.Anonymous.ullLong,
                            connected: info.fConnected.as_bool(),
                            paired: info.fAuthenticated.as_bool(),
                            is_xiaomi,
                            cod,
                        });
                    }
                    if BluetoothFindNextDevice(find, &mut info).is_err() {
                        break;
                    }
                }
                let _ = BluetoothFindDeviceClose(find);
            }
        }

        let _ = BluetoothFindRadioClose(radio_find);
    }

    // Sort: connected first, then Xiaomi/Redmi, then paired, then alphabetical.
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.is_xiaomi.cmp(&a.is_xiaomi))
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    logger::log(
        "scan",
        format!(
            "live={} found={} devices",
            live_inquiry,
            devices.len()
        ),
    );
    Ok(devices)
}

fn utf16_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Bluetooth Major Device Class 0x04 = Audio/Video (headphones, headsets, speakers).
fn is_audio_cod(cod: u32) -> bool {
    ((cod >> 8) & 0x1F) == 0x04
}

pub fn is_xiaomi_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("redmi")
        || n.contains("xiaomi")
        || n.contains("airdots")
        || n.contains("mi buds")
        || n.contains("mi air")
        || n.contains("openwear")
        || n.contains("clipbuds")
        || n.contains("clip neo")
        || name.contains("小米")
        || name.contains("红米")
}

fn is_known_audio_name(name: &str) -> bool {
    let n = name.to_lowercase();
    const KEYWORDS: &[&str] = &[
        "buds",
        "airpods",
        "pods",
        "sony",
        "wf-",
        "wh-",
        "freebuds",
        "galaxy",
        "bose",
        "jbl",
        "sennheiser",
        "edifier",
        "moondrop",
        "enco",
        "nothing",
        "beats",
        "marshall",
        "soundcore",
        "anker",
        "huawei",
        "oppo",
        "vivo",
        "oneplus",
        "realme",
        "headphone",
        "earbud",
        "earphone",
        "tws",
    ];
    KEYWORDS.iter().any(|k| n.contains(k))
}

/// Pair (if not paired yet) and enable Windows A2DP Audio Sink & HFP services for a device.
pub fn pair_and_connect_audio(address: u64) -> std::result::Result<(), String> {
    logger::log("pair", format!("pair_and_connect_audio addr={address:012X}"));

    // 1. Pair via WinRT if not already paired.
    let device = wait_op(
        BluetoothDevice::FromBluetoothAddressAsync(address).map_err(|e| e.to_string())?,
        DEFAULT_TIMEOUT,
    )
    .map_err(|e| format!("BluetoothDevice lookup failed: {e}"))?;

    let mut newly_paired = false;
    if let Ok(dev_info) = device.DeviceInformation() {
        if let Ok(pairing) = dev_info.Pairing() {
            let is_paired = pairing.IsPaired().unwrap_or(false);
            if !is_paired {
                logger::log(
                    "pair",
                    format!("Initiating silent custom pairing for {address:012X}"),
                );
                if let Ok(custom) = pairing.Custom() {
                    let handler = TypedEventHandler::<
                        DeviceInformationCustomPairing,
                        DevicePairingRequestedEventArgs,
                    >::new(|_sender, args| {
                        if let Some(args) = args.as_ref() {
                            let _ = args.Accept();
                        }
                        Ok(())
                    });
                    let token = custom
                        .PairingRequested(&handler)
                        .map_err(|e| format!("PairingRequested hook failed: {e}"))?;
                    let res = wait_op(
                        custom
                            .PairAsync(
                                DevicePairingKinds::ConfirmOnly | DevicePairingKinds::ProvidePin,
                            )
                            .map_err(|e| e.to_string())?,
                        std::time::Duration::from_secs(20),
                    )
                    .map_err(|e| format!("Silent pairing failed: {e}"))?;
                    let _ = custom.RemovePairingRequested(token);
                    let status = res.Status().map(|s| s.0).unwrap_or(-1);
                    logger::log("pair", format!("Custom PairAsync status={status}"));
                    newly_paired = status == 0;
                }
            }
        }
    }

    // 2. Only invoke BluetoothSetServiceState when newly paired AND Windows has not already
    // auto-connected the audio profiles — calling it on an already-connected/paired device
    // restarts the A2DP driver and causes a spurious disconnect/reconnect chime.
    if newly_paired {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let already_connected = device
            .ConnectionStatus()
            .map(|s| s == BluetoothConnectionStatus::Connected)
            .unwrap_or(false);
        if !already_connected {
            unsafe {
                let mut radio = HANDLE::default();
                let radio_params = BLUETOOTH_FIND_RADIO_PARAMS {
                    dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
                };
                if let Ok(radio_find) = BluetoothFindFirstRadio(&radio_params, &mut radio) {
                    if !radio_find.is_invalid() {
                        let mut info = BLUETOOTH_DEVICE_INFO {
                            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                            ..Default::default()
                        };
                        info.Address.Anonymous.ullLong = address;
                        let a2dp_rc = BluetoothSetServiceState(
                            Some(radio),
                            &info,
                            &A2DP_SINK_UUID,
                            BLUETOOTH_SERVICE_ENABLE,
                        );
                        let hfp_rc = BluetoothSetServiceState(
                            Some(radio),
                            &info,
                            &HFP_UUID,
                            BLUETOOTH_SERVICE_ENABLE,
                        );
                        let _ = CloseHandle(radio);
                        logger::log(
                            "audio",
                            format!(
                                "BluetoothSetServiceState addr={address:012X} a2dp={a2dp_rc} hfp={hfp_rc}"
                            ),
                        );
                        let _ = BluetoothFindRadioClose(radio_find);
                    }
                }
            }
        } else {
            logger::log(
                "audio",
                format!("Skipping BluetoothSetServiceState for {address:012X}: already connected after pairing"),
            );
        }
    }

    Ok(())
}

/// Actively trigger Windows Bluetooth audio driver (`BthA2dp` / `BthHFAud`) to
/// reconnect A2DP/HFP profiles immediately via `KSPROPERTY_ONESHOT_RECONNECT`,
/// matching the behavior of Windows Settings -> Bluetooth -> Connect.
pub fn reconnect_bluetooth_audio(address: u64) -> std::result::Result<usize, String> {
    // KSPROPSETID_BtAudio = {7FA06C40-B8F6-4C7E-8556-E8C33A12E54D}
    const KSPROPSETID_BTAUDIO: GUID =
        GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
    const KSPROPERTY_ONESHOT_RECONNECT: u32 = 0;

    let mac_needle = format!("{address:012x}");
    logger::log(
        "audio",
        format!("Triggering KSPROPERTY_ONESHOT_RECONNECT for {address:012X}"),
    );

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> std::result::Result<usize, String> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;

            let collection = enumerator
                .EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATE_ACTIVE.0))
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
                    if !lower.contains(&mac_needle) {
                        continue;
                    }
                    if !seen_adapters.insert(lower.clone()) {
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
                    let rc = ks_ctrl.KsProperty(
                        &mut prop,
                        std::mem::size_of::<KSIDENTIFIER>() as u32,
                        std::ptr::null_mut(),
                        0,
                        &mut bytes_returned,
                    );
                    match rc {
                        Ok(()) => {
                            triggered += 1;
                            logger::log(
                                "audio",
                                format!("KSPROPERTY_ONESHOT_RECONNECT ok on {adapter_id}"),
                            );
                        }
                        Err(e) => {
                            logger::log(
                                "audio",
                                format!("KSPROPERTY_ONESHOT_RECONNECT err on {adapter_id}: {e}"),
                            );
                        }
                    }
                }
            }

            logger::log(
                "audio",
                format!(
                    "KSPROPERTY_ONESHOT_RECONNECT finished for {address:012X}: triggered={triggered}"
                ),
            );
            Ok(triggered)
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

/// Disconnect a Bluetooth Classic device at the Windows Bluetooth radio level
/// via `IOCTL_BTH_DISCONNECT_DEVICE` (drops ACL / A2DP / HFP / RFCOMM links
/// while keeping the device paired and its audio services enabled).
pub fn disconnect_bluetooth_device(address: u64) -> std::result::Result<(), String> {
    const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x0041_000C;
    logger::log(
        "disconnect",
        format!("Sending IOCTL_BTH_DISCONNECT_DEVICE for {address:012X}"),
    );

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
                    logger::log(
                        "disconnect",
                        format!("IOCTL_BTH_DISCONNECT_DEVICE succeeded for {address:012X}"),
                    );
                    break;
                }
                Err(e) => {
                    logger::log(
                        "disconnect",
                        format!("IOCTL_BTH_DISCONNECT_DEVICE failed for {address:012X}: {e}"),
                    );
                    last_err = Some(e.to_string());
                }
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

/// Probe all RFCOMM service UUIDs exposed by a Bluetooth device (for diagnostics export).
pub fn probe_all_rfcomm_services(address: u64) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(op) = BluetoothDevice::FromBluetoothAddressAsync(address) else {
        return vec!["<FromBluetoothAddressAsync failed>".to_string()];
    };
    let Ok(device) = wait_op(op, DEFAULT_TIMEOUT) else {
        return vec!["<BluetoothDevice timeout/error>".to_string()];
    };
    let Ok(svc_op) = device.GetRfcommServicesWithCacheModeAsync(BluetoothCacheMode::Uncached) else {
        return vec!["<GetRfcommServices failed>".to_string()];
    };
    let Ok(result) = wait_op(svc_op, std::time::Duration::from_secs(8)) else {
        return vec!["<GetRfcommServices timeout/error>".to_string()];
    };
    let Ok(services) = result.Services() else {
        return out;
    };
    let count = services.Size().unwrap_or(0);
    for i in 0..count {
        if let Ok(svc) = services.GetAt(i) {
            let uuid = svc
                .ServiceId()
                .and_then(|id| id.Uuid())
                .map(|g| format!("{g:?}"))
                .unwrap_or_else(|_| "?".to_string());
            let chan = svc
                .ConnectionServiceName()
                .map(|s| s.to_string())
                .unwrap_or_else(|_| "?".to_string());
            out.push(format!("uuid={uuid} channel={chan}"));
        }
    }
    if out.is_empty() {
        out.push("<no RFCOMM services reported>".to_string());
    }
    out
}

/// Open an RFCOMM StreamSocket to the Xiaomi control service, trying multiple
/// known UUIDs (`0xFD2D`, standard SPP `0x1101`, `0xAF00`) with brief retry on WSAEADDRINUSE.
pub fn connect_rfcomm(address: u64) -> Result<StreamSocket> {
    const ADDR_IN_USE: i32 = 0x8007_2740u32 as i32;
    let mut attempt = 0;
    loop {
        match connect_rfcomm_once(address) {
            Ok(s) => return Ok(s),
            Err(e) if e.code().0 == ADDR_IN_USE && attempt < 6 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            Err(e) => return Err(e),
        }
    }
}

fn connect_rfcomm_once(address: u64) -> Result<StreamSocket> {
    logger::log("rfcomm", format!("Connecting to {address:012X}"));
    let device = wait_op(
        BluetoothDevice::FromBluetoothAddressAsync(address)?,
        DEFAULT_TIMEOUT,
    )?;

    let find_best_service = |cache_mode: BluetoothCacheMode| -> Option<(&'static str, RfcommDeviceService)> {
        let svc_op = device.GetRfcommServicesWithCacheModeAsync(cache_mode).ok()?;
        let result = wait_op(svc_op, DEFAULT_TIMEOUT).ok()?;
        let services = result.Services().ok()?;
        let count = services.Size().unwrap_or(0);
        let mut best: Option<(usize, &'static str, RfcommDeviceService)> = None;
        for i in 0..count {
            let Ok(svc) = services.GetAt(i) else { continue };
            let Ok(svc_id) = svc.ServiceId() else { continue };
            let Ok(uuid) = svc_id.Uuid() else { continue };
            if let Some((prio, (label, _))) = XIAOMI_CTRL_UUIDS
                .iter()
                .enumerate()
                .find(|(_, (_, g))| *g == uuid)
            {
                if best.as_ref().map_or(true, |(bp, _, _)| prio < *bp) {
                    best = Some((prio, *label, svc));
                }
            }
        }
        best.map(|(_, label, svc)| {
            logger::log(
                "rfcomm",
                format!("Matched service {label} (cache={cache_mode:?}) on {address:012X}"),
            );
            (label, svc)
        })
    };

    // Prefer Cached first (instant, avoids missing xiaomi-fd2d while ACL/A2DP is still settling
    // and accidentally falling back to non-auth spp-1101); fall back to Uncached if needed.
    let chosen = find_best_service(BluetoothCacheMode::Cached)
        .or_else(|| find_best_service(BluetoothCacheMode::Uncached));

    let Some((label, service)) = chosen else {
        let all = probe_all_rfcomm_services(address);
        logger::log(
            "rfcomm",
            format!(
                "No known Xiaomi RFCOMM UUID on {address:012X}; available: {}",
                all.join("; ")
            ),
        );
        return Err(Error::new(
            HRESULT(-1),
            "Xiaomi RFCOMM control service not found on device (export diagnostics log to inspect UUIDs)",
        ));
    };

    let socket = StreamSocket::new()?;
    let host = service.ConnectionHostName()?;
    let name = service.ConnectionServiceName()?;
    logger::log("rfcomm", format!("Opening socket via {label} ch={name}"));
    wait_action(
        socket.ConnectWithProtectionLevelAsync(&host, &name, SocketProtectionLevel::PlainSocket)?,
        DEFAULT_TIMEOUT,
    )?;
    logger::log("rfcomm", format!("Socket opened on {address:012X}"));
    Ok(socket)
}
