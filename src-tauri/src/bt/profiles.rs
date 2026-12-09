// Device profiles: comprehensive 2024–2026 Xiaomi & Redmi TWS earbud lineup.
// Shared protocol family: transport/framing/auth are identical (BES + Airoha chips);
// profiles declare discovery name patterns (EN + ZH) and full feature sets.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Features {
    pub anc: bool,
    pub transparency: bool,
    pub ear_detection: bool,
    pub equalizer: bool,
    pub dual_connection: bool,
}

const FULL_FEATURES: Features = Features {
    anc: true,
    transparency: true,
    ear_detection: true,
    equalizer: true,
    dual_connection: true,
};

const BASIC_ANC_FEATURES: Features = Features {
    anc: true,
    transparency: true,
    ear_detection: false,
    equalizer: true,
    dual_connection: true,
};

#[derive(Debug, Clone, Serialize)]
pub struct DeviceProfile {
    pub model: &'static str,
    pub name_pattern: &'static str,
    pub features: Features,
}

pub const PROFILES: &[DeviceProfile] = &[
    // ---- REDMI Buds 8 series (2025–2026) ----
    DeviceProfile { model: "REDMI Buds 8 Pro", name_pattern: "REDMI Buds 8 Pro", features: FULL_FEATURES },
    DeviceProfile { model: "REDMI Buds 8 Active", name_pattern: "REDMI Buds 8 Active", features: FULL_FEATURES },
    DeviceProfile { model: "REDMI Buds 8 Active", name_pattern: "REDMI Buds 8 活力版", features: FULL_FEATURES },
    DeviceProfile { model: "REDMI Buds 8 Lite", name_pattern: "REDMI Buds 8 Lite", features: BASIC_ANC_FEATURES },
    DeviceProfile { model: "REDMI Buds 8 Lite", name_pattern: "REDMI Buds 8 青春版", features: BASIC_ANC_FEATURES },
    DeviceProfile { model: "REDMI Buds 8S", name_pattern: "REDMI Buds 8S", features: FULL_FEATURES },
    DeviceProfile { model: "REDMI Buds 8", name_pattern: "REDMI Buds 8", features: FULL_FEATURES },
    // ---- Redmi Buds 7 series ----
    DeviceProfile { model: "Redmi Buds 7S", name_pattern: "Redmi Buds 7S", features: FULL_FEATURES },
    // ---- Redmi Buds 6 series (2024–2025) ----
    DeviceProfile { model: "REDMI Buds 6 Pro Gaming", name_pattern: "REDMI Buds 6 Pro Gaming", features: FULL_FEATURES },
    DeviceProfile { model: "REDMI Buds 6 Pro Gaming", name_pattern: "REDMI Buds 6 Pro 电竞版", features: FULL_FEATURES },
    DeviceProfile { model: "REDMI Buds 6 Pro", name_pattern: "REDMI Buds 6 Pro", features: FULL_FEATURES },
    DeviceProfile { model: "Redmi Buds 6 Active", name_pattern: "Redmi Buds 6 Active", features: BASIC_ANC_FEATURES },
    DeviceProfile { model: "Redmi Buds 6 Lite", name_pattern: "Redmi Buds 6 Lite", features: BASIC_ANC_FEATURES },
    DeviceProfile { model: "Redmi Buds 6 Lite", name_pattern: "Redmi Buds 6 青春版", features: BASIC_ANC_FEATURES },
    DeviceProfile { model: "Redmi Buds 6S", name_pattern: "Redmi Buds 6S", features: FULL_FEATURES },
    DeviceProfile { model: "Redmi Buds 6 Play", name_pattern: "Redmi Buds 6 Play", features: BASIC_ANC_FEATURES },
    DeviceProfile { model: "Redmi Buds 6", name_pattern: "Redmi Buds 6", features: FULL_FEATURES },
    // ---- Redmi Buds 5 series ----
    DeviceProfile { model: "Redmi Buds 5 Pro Gaming", name_pattern: "Redmi Buds 5 Pro Gaming", features: FULL_FEATURES },
    DeviceProfile { model: "Redmi Buds 5 Pro Gaming", name_pattern: "Redmi Buds 5 Pro 电竞版", features: FULL_FEATURES },
    DeviceProfile { model: "Redmi Buds 5 Pro", name_pattern: "Redmi Buds 5 Pro", features: FULL_FEATURES },
    DeviceProfile { model: "Redmi Buds 5", name_pattern: "Redmi Buds 5", features: FULL_FEATURES },
    // ---- Xiaomi Buds flagship series (2024–2026) ----
    DeviceProfile { model: "Xiaomi Buds 6", name_pattern: "Xiaomi Buds 6", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi Buds 5 Pro Wi-Fi", name_pattern: "Xiaomi Buds 5 Pro Wi-Fi", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi Buds 5 Pro", name_pattern: "Xiaomi Buds 5 Pro", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi Buds 5", name_pattern: "Xiaomi Buds 5", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi Buds 4 Pro", name_pattern: "Xiaomi Buds 4 Pro", features: FULL_FEATURES },
    // ---- Open-ear & Clip series (2024–2026) ----
    DeviceProfile { model: "Xiaomi OpenWear Stereo Pro", name_pattern: "OpenWear Stereo Pro", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi OpenWear Stereo Pro", name_pattern: "开放式耳机 Pro", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi OpenWear Stereo", name_pattern: "OpenWear Stereo", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi OpenWear Stereo", name_pattern: "开放式耳机", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi ClipBuds", name_pattern: "ClipBuds", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi ClipBuds", name_pattern: "耳夹式耳机", features: FULL_FEATURES },
    DeviceProfile { model: "REDMI Clip Neo", name_pattern: "Clip Neo", features: FULL_FEATURES },
    DeviceProfile { model: "Xiaomi Air 5", name_pattern: "Xiaomi Air 5", features: FULL_FEATURES },
    // ---- Legacy Redmi Buds ----
    DeviceProfile { model: "Redmi Buds 4 Active", name_pattern: "Redmi Buds 4 Active", features: BASIC_ANC_FEATURES },
    DeviceProfile { model: "Redmi Buds 3 Pro", name_pattern: "Redmi Buds 3 Pro", features: FULL_FEATURES },
];

/// Match an advertised device name to a profile. Falls back to a generic profile
/// for unknown REDMI/Xiaomi buds so the app still works with new models.
pub fn match_profile(device_name: &str) -> Option<&'static DeviceProfile> {
    let name_lower = device_name.to_lowercase();
    // Longer patterns first so "REDMI Buds 6 Pro Gaming" doesn't match "REDMI Buds 6".
    let mut best: Option<&DeviceProfile> = None;
    for p in PROFILES {
        if name_lower.contains(&p.name_pattern.to_lowercase()) {
            if best.map_or(true, |b| p.name_pattern.len() > b.name_pattern.len()) {
                best = Some(p);
            }
        }
    }
    if best.is_some() {
        return best;
    }
    if name_lower.contains("redmi")
        || name_lower.contains("xiaomi")
        || device_name.contains("小米")
        || device_name.contains("红米")
    {
        static GENERIC: DeviceProfile = DeviceProfile {
            model: "Xiaomi / Redmi Buds",
            name_pattern: "",
            features: FULL_FEATURES,
        };
        Some(&GENERIC)
    } else {
        None
    }
}
