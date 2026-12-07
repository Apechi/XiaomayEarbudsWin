<div align="center">

# Xiaomi Earbuds for Windows (XiaomayEarbudsWin)

**A fast, native Windows desktop companion for Xiaomi / Redmi TWS Earbuds — live battery, ANC, 10-band EQ, silent in-app pairing, tray quick flyout & system-wide convolution reverb.**

**小米 / 红米耳机 Windows 桌面端伴侣 — 实时电量、降噪切换、10 段均衡器、应用内静默配对、托盘快捷浮窗与全局卷积混响。**

[![Release](https://img.shields.io/badge/release-v0.3.1-2f6ff2)](https://github.com/Hona-Cao/XiaomayEarbudsWin/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11-0078d4)](#)
[![Built with](https://img.shields.io/badge/built%20with-Tauri%202%20%C2%B7%20Rust-ffc131)](#)
[![License](https://img.shields.io/badge/license-MIT-2eb66b)](LICENSE)

<br/>

<img src="docs/preview.png" alt="Xiaomi Earbuds for Windows — Main Dashboard & Tray Quick Flyout" width="880" />

</div>

---

## Highlights / 核心特性

- **Dual-Chip Protocol Engine (BES + Airoha) / 双芯片协议支持**
  - Direct Bluetooth Classic RFCOMM communication (`0xFD2D` / `0x1101` / `0xAF00` fallback) with fixed SAFER+ mutual authentication (`rotate_right(5)`), supporting both **BES** (e.g. **REDMI Buds 8**) and strict-auth **Airoha** (e.g. **Redmi Buds 5 Pro Gaming**) models.
  - Smart initial-sync retry during active A2DP music playback and reliable manual-disconnect suppression (never auto-reconnects right after clicking Disconnect).
- **Silent In-App Bluetooth Pairing / 应用内静默配对**
  - Live nearby Bluetooth inquiry scan + WinRT `DeviceInformationCustomPairing` silent pairing & automatic A2DP/HFP audio profile activation — no jarring Windows OS pairing popup.
- **Native Tray Quick Flyout & System Volume / 托盘快捷浮窗与系统音量**
  - Left-click tray icon to toggle an always-on-top, frameless quick panel with live Left / Right / Case battery, ANC switching, native Windows Core Audio master volume & mute, and global reverb toggle.
  - Automatic first-connect popup with instant cold-start state sync; right-click for native menu; double-click to open main window.
- **Global System-Wide Convolution Reverb (Equalizer APO) / 全局系统混响**
  - Built-in **13 studio impulse response presets** (from `any-listen`) + custom `.wav` import, calibrated W3C `ConvolverNode` RMS normalization, automatic `44.1 kHz` / `48 kHz` sample-rate matching, one-click Equalizer APO installer, and `DeviceSelector.exe` launcher.
- **Full Earbud Controls / 全功能耳机控制**
  - **Noise Control**: Off / Noise Cancellation / Transparency (two-way live sync) + Adaptive ANC / Customized ANC + effect strength sliders.
  - **Equalizer**: Presets + 10-band live custom curve (`62 Hz – 16 kHz`).
  - **Audio Effects & Utilities**: Wearing detection, Find earbuds (Ring L / Ring R / Stop), Dual connection, Adaptive sound, Auto answer, and full Left/Right Gesture customization.
- **Official Transparent Model Imagery / 官方透明耳机渲染图**
  - Automatically detects hardware model & colorway and fetches a lightweight single transparent `.webp` render (~15 KB) on demand — zero animation overhead, zero wrong-model flash.
- **100% Bilingual (EN / 中文) & Portable / 完整中英双语便携版**
  - Instant EN/ZH switching across main window, flyout, and tray menu with persistent `config.json`, single-instance lock, Windows autostart (`--minimized`), and one-click Diagnostics log export.

---

## Download & Install / 下载与使用

Grab the latest portable ZIP from [**Releases**](https://github.com/Hona-Cao/XiaomayEarbudsWin/releases):

1. Unzip `XiaomiEarbuds-Win-Portable-v0.3.1.zip` to any writable folder (e.g. `D:\Apps\XiaomiEarbuds`).
2. Run `XiaomiEarbuds.exe` — settings are stored portably in `config.json` right next to the executable.
3. *(Optional, for Global Reverb)* Open **Global Reverb → Install Equalizer APO**, then click **Select devices** to check your earbuds once in Equalizer APO's `DeviceSelector.exe`.

> **Requirements:** Windows 10 / 11 (x64) with Bluetooth.

---

## Tested Devices / 已实测设备

| Device | Chip / Protocol | Status |
|---|---|---|
| **REDMI Buds 8** | BES (`VID 0x02B0`) | End-to-end verified |
| **Redmi Buds 5 Pro Gaming** | Airoha (`VID 0x0094`) | End-to-end verified |
| **Redmi Buds 8 Lite / Active / Pro** | BES / Redmi Buds family | Supported |
| **Redmi Buds 6 / 6 Pro / 5 Pro / 4 / 3 Pro** | Redmi Buds family | Supported |
| **Other Xiaomi / Redmi TWS** | Generic fallback | Battery + ANC supported |

---

## Build from Source / 从源码编译

Requires **Node.js**, **Rust**, and **Visual Studio Build Tools (MSVC x64)**:

```cmd
git clone https://github.com/Hona-Cao/XiaomayEarbudsWin.git
cd XiaomayEarbudsWin
npm install

:: Build portable release -> dist-portable\XiaomiEarbuds\XiaomiEarbuds.exe
build-portable.cmd
```

---

## Credits & Attribution / 致谢

- Originally forked from [**Apechi/XiaomayEarbudsWin**](https://github.com/Apechi/XiaomayEarbudsWin) (MIT) and extensively expanded for multi-chip support, silent pairing, tray flyout, global APO reverb, full i18n, and portable distribution.
- [**Gadgetbridge**](https://codeberg.org/Freeyourgadget/Gadgetbridge) — Bluetooth protocol & SAFER+ authentication research.
- [**any-listen**](https://github.com/any-listen) — 13 calibrated convolution reverb impulse responses.
- [**Tauri 2**](https://tauri.app) & [**Lucide**](https://lucide.dev) — Desktop framework and icons.

## Disclaimer / 免责声明

This is an independent open-source community project and is **not affiliated with or endorsed by Xiaomi Corporation or Redmi**. All product names and trademarks belong to their respective owners.

## License

MIT — see [LICENSE](LICENSE).
