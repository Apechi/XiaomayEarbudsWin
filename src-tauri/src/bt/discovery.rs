// Discovery, pairing, audio-profile activation, and RFCOMM transport over Bluetooth Classic.

use serde::Serialize;
use windows::core::{Error, GUID, HRESULT, Result};

use windows::Devices::Bluetooth::Rfcomm::{RfcommDeviceService, RfcommServiceId};
use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothDevice};
use windows::Devices::Enumeration::{
    DeviceInformationCustomPairing, DevicePairingKinds, DevicePairingRequestedEventArgs,
};
use windows::Foundation::TypedEventHandler;
use windows::Networking::Sockets::{SocketProtectionLevel, StreamSocket};
use windows::Win32::Devices::Bluetooth::{
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio,
    BluetoothFindNextDevice, BluetoothFindRadioClose, BluetoothSetServiceState,
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS,
    BLUETOOTH_SERVICE_ENABLE,
};
use windows::Win32::Foundation::HANDLE;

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
    n.contains("redmi") || n.contains("xiaomi") || n.contains("airdots") || n.contains("mi buds")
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
                }
            }
        }
    }

    // 2. Enable A2DP Audio Sink & HFP services via Win32 BluetoothSetServiceState.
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

    Ok(())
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

    let mut chosen: Option<(&str, RfcommDeviceService)> = None;
    for (label, guid) in XIAOMI_CTRL_UUIDS {
        let Ok(service_id) = RfcommServiceId::FromUuid(*guid) else {
            continue;
        };
        let Ok(op) =
            device.GetRfcommServicesForIdWithCacheModeAsync(&service_id, BluetoothCacheMode::Uncached)
        else {
            continue;
        };
        if let Ok(result) = wait_op(op, DEFAULT_TIMEOUT) {
            if let Ok(services) = result.Services() {
                if services.Size().unwrap_or(0) > 0 {
                    if let Ok(svc) = services.GetAt(0) {
                        logger::log("rfcomm", format!("Matched service {label} on {address:012X}"));
                        chosen = Some((label, svc));
                        break;
                    }
                }
            }
        }
    }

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
