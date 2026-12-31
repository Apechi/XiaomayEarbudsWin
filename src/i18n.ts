import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";

export type Locale = "en" | "zh-CN" | "id";
export type LocalePreference = "system" | Locale;

const STORAGE_KEY = "xiaomi_earbuds_locale";

export const messages: Record<Locale, Record<string, string>> = {
  en: {
    "app.title": "Xiaomi Earbuds",
    "app.popupTitle": "Xiaomi Earbuds Quick Controls",
    "app.subtitle": "Manage your earphones",
    "action.addDevice": "Add a device",
    "action.close": "Close",
    "action.back": "Back",
    "action.connect": "Connect",
    "action.connectDevice": "Connect a device",
    "action.disconnect": "Disconnect",
    "action.install": "Install",
    "action.dismiss": "Dismiss",
    "action.dismissUpdate": "Dismiss update",
    "action.openApp": "Open app",
    "action.openAppTitle": "Open Xiaomi Earbuds",
    "action.mute": "Mute",
    "action.settings": "Settings",

    "status.connected": "Connected",
    "status.connectedLower": "connected",
    "status.connecting": "Connecting…",
    "status.notConnected": "Not connected",
    "status.disconnected": "Disconnected: {reason}",
    "status.unknownModel": "Unknown model",
    "status.scanning": "Scanning…",
    "status.noBuds": "No buds found — wake them up and try again",
    "status.scanFailed": "Scan failed: {error}",

    "battery.aria": "Battery",
    "battery.left": "Left",
    "battery.right": "Right",
    "battery.case": "Case",

    "anc.title": "Noise control",
    "anc.off": "Off",
    "anc.on": "Noise cancellation",
    "anc.onShort": "ANC",
    "anc.transparency": "Transparency",

    "nav.eq": "Equalizer",
    "nav.effects": "Audio effects",
    "nav.gestures": "Gestures",
    "setting.autostart": "Start with Windows",
    "setting.checkUpdates": "Check for updates",
    "setting.language": "Language",
    "setting.languageDesc": "Choose the display language",
    "setting.langSystem": "Follow system",
    "setting.langEn": "English",
    "setting.langZh": "简体中文",
    "setting.langId": "Bahasa Indonesia",
    "setting.settingsFoot": "Language changes apply immediately across all windows and the system tray.",

    "update.available": "Update available",
    "update.availableVer": "v{version} available",
    "update.checking": "Checking…",
    "update.upToDate": "v{version} · Up to date",
    "update.checkFailed": "Could not check for updates",
    "update.downloading": "Downloading…",
    "update.downloadingPct": "Downloading… {pct}%",
    "update.downloadingUpdate": "Downloading update…",
    "update.downloadingUpdatePct": "Downloading update… {pct}%",
    "update.installing": "Installing…",
    "update.installingUpdate": "Installing update…",
    "update.launching": "Launching installer…",
    "update.failed": "Update failed",

    "eq.title": "Equalizer",
    "eq.sub": "Sound shaping, applied on the buds",
    "eq.presets": "Presets",
    "eq.preset.21": "Balanced",
    "eq.preset.6": "Treble",
    "eq.preset.5": "Bass",
    "eq.preset.1": "Voice",
    "eq.preset.7": "Volume",
    "eq.preset.10": "Custom",
    "eq.customCurve": "Custom curve",
    "eq.aboutTitle": "About",
    "eq.about":
      "The equalizer runs on the buds themselves — settings apply to everything you play and sync to both buds instantly.",
    "eq.factBands": "10 bands, 62 Hz – 16 kHz",
    "eq.factLive": "Changes apply live",
    "eq.factPresetEmpty": "Preset: —",
    "eq.factPreset": "Preset: {name}",
    "eq.code": "code {code}",

    "gestures.title": "Gestures",
    "gestures.sub": "What each tap does on each bud",
    "gestures.single": "Single tap",
    "gestures.double": "Double tap",
    "gestures.triple": "Triple tap",
    "gestures.long": "Long press",
    "gestures.note": "Changes are sent to the buds immediately — try one out with music playing.",
    "gestures.notSet": "Not set",
    "gestures.unknown": "Unknown ({code})",
    "gestures.act.0": "Voice assistant",
    "gestures.act.1": "Play / pause",
    "gestures.act.2": "Previous track",
    "gestures.act.3": "Next track",
    "gestures.act.4": "Volume up",
    "gestures.act.5": "Volume down",
    "gestures.act.6": "Noise control",
    "gestures.act.8": "None",

    "effects.title": "Audio effects",
    "effects.sub": "Smart features of your buds",
    "effects.dual": "Dual connection",
    "effects.dualDesc": "Stay connected to two devices at once",
    "effects.adaptiveSound": "Adaptive sound",
    "effects.adaptiveSoundDesc": "Auto-adjust noise control to your surroundings",
    "effects.autoAnswer": "Auto answer",
    "effects.autoAnswerDesc": "Answer calls when you put a bud in your ear",
    "effects.adaptiveAnc": "Adaptive ANC",
    "effects.adaptiveAncDesc": "Noise cancelling that adapts to your ear fit",
    "effects.customizedAnc": "Customized ANC",
    "effects.customizedAncDesc": "Fine-tune noise cancelling to your hearing",
    "effects.strengthTitle": "Effect strength",
    "effects.strengthAnc": "Noise cancelling",
    "effects.strengthTransparency": "Transparency",

    "empty.title": "No earphones connected",
    "empty.desc":
      "Open your buds' lid and make sure they're powered on and within range, then add them below.",

    "picker.foot":
      "Supports Redmi / Xiaomi Buds (3 Pro, 4, 5 Pro, 6, 8 …) — one active connection at a time.",

    "popup.volume": "Windows volume",
  },
  "zh-CN": {
    "app.title": "Xiaomi Earbuds",
    "app.popupTitle": "Xiaomi Earbuds 快捷控制",
    "app.subtitle": "管理你的耳机",
    "action.addDevice": "添加设备",
    "action.close": "关闭",
    "action.back": "返回",
    "action.connect": "连接",
    "action.connectDevice": "连接设备",
    "action.disconnect": "断开连接",
    "action.install": "安装",
    "action.dismiss": "忽略",
    "action.dismissUpdate": "忽略更新",
    "action.openApp": "打开主界面",
    "action.openAppTitle": "打开 Xiaomi Earbuds",
    "action.mute": "静音",
    "action.settings": "设置",

    "status.connected": "已连接",
    "status.connectedLower": "已连接",
    "status.connecting": "连接中…",
    "status.notConnected": "未连接",
    "status.disconnected": "已断开：{reason}",
    "status.unknownModel": "未知型号",
    "status.scanning": "正在扫描…",
    "status.noBuds": "未找到耳机 — 请打开盒盖唤醒后重试",
    "status.scanFailed": "扫描失败：{error}",

    "battery.aria": "电量",
    "battery.left": "左耳",
    "battery.right": "右耳",
    "battery.case": "充电盒",

    "anc.title": "降噪控制",
    "anc.off": "关闭",
    "anc.on": "降噪",
    "anc.onShort": "降噪",
    "anc.transparency": "通透",

    "nav.eq": "均衡器",
    "nav.effects": "音效",
    "nav.gestures": "手势",
    "setting.autostart": "开机自启",
    "setting.checkUpdates": "检查更新",
    "setting.language": "语言",
    "setting.languageDesc": "选择界面显示语言",
    "setting.langSystem": "跟随系统",
    "setting.langEn": "English",
    "setting.langZh": "简体中文",
    "setting.langId": "Bahasa Indonesia",
    "setting.settingsFoot": "语言切换会立即应用到所有窗口和系统托盘。",

    "update.available": "有可用更新",
    "update.availableVer": "v{version} 可用",
    "update.checking": "正在检查…",
    "update.upToDate": "v{version} · 已是最新",
    "update.checkFailed": "检查更新失败",
    "update.downloading": "下载中…",
    "update.downloadingPct": "下载中… {pct}%",
    "update.downloadingUpdate": "正在下载更新…",
    "update.downloadingUpdatePct": "正在下载更新… {pct}%",
    "update.installing": "安装中…",
    "update.installingUpdate": "正在安装更新…",
    "update.launching": "正在启动安装程序…",
    "update.failed": "更新失败",

    "eq.title": "均衡器",
    "eq.sub": "声音调校，直接应用于耳机",
    "eq.presets": "预设",
    "eq.preset.21": "均衡",
    "eq.preset.6": "高音增强",
    "eq.preset.5": "低音增强",
    "eq.preset.1": "人声增强",
    "eq.preset.7": "音量增强",
    "eq.preset.10": "自定义",
    "eq.customCurve": "自定义曲线",
    "eq.aboutTitle": "说明",
    "eq.about":
      "均衡器运行在耳机本体上，设置会影响所有播放内容并实时同步到左右双耳。",
    "eq.factBands": "10 段均衡，62 Hz – 16 kHz",
    "eq.factLive": "调整实时生效",
    "eq.factPresetEmpty": "当前预设：—",
    "eq.factPreset": "当前预设：{name}",
    "eq.code": "代码 {code}",

    "gestures.title": "手势",
    "gestures.sub": "自定义左右耳的触控操作",
    "gestures.single": "单击",
    "gestures.double": "双击",
    "gestures.triple": "三击",
    "gestures.long": "长按",
    "gestures.note": "修改会立即发送到耳机 — 播放音乐时即可试一试。",
    "gestures.notSet": "未设置",
    "gestures.unknown": "未知 ({code})",
    "gestures.act.0": "语音助手",
    "gestures.act.1": "播放 / 暂停",
    "gestures.act.2": "上一曲",
    "gestures.act.3": "下一曲",
    "gestures.act.4": "音量加",
    "gestures.act.5": "音量减",
    "gestures.act.6": "降噪控制",
    "gestures.act.8": "无操作",

    "effects.title": "音效",
    "effects.sub": "耳机的智能功能开关",
    "effects.dual": "双设备连接",
    "effects.dualDesc": "同时保持连接两台设备",
    "effects.adaptiveSound": "自适应声音",
    "effects.adaptiveSoundDesc": "根据周围环境自动调节降噪模式",
    "effects.autoAnswer": "自动接听",
    "effects.autoAnswerDesc": "戴上耳机时自动接听来电",
    "effects.adaptiveAnc": "自适应降噪",
    "effects.adaptiveAncDesc": "根据佩戴贴合度自适应调节降噪",
    "effects.customizedAnc": "个性化降噪",
    "effects.customizedAncDesc": "根据个人听感微调降噪效果",
    "effects.strengthTitle": "效果强度",
    "effects.strengthAnc": "降噪强度",
    "effects.strengthTransparency": "通透强度",

    "empty.title": "未连接耳机",
    "empty.desc": "请打开耳机盒盖，确保耳机已开机且在附近，然后点击下方添加。",

    "picker.foot":
      "支持 Redmi / Xiaomi Buds（3 Pro、4、5 Pro、6、8 等）— 同时仅保持一个活动连接。",

    "popup.volume": "Windows 音量",
  },
  id: {
    "app.title": "Xiaomi Earbuds",
    "app.popupTitle": "Kontrol Cepat Xiaomi Earbuds",
    "app.subtitle": "Kelola earbud Anda",
    "action.addDevice": "Tambah perangkat",
    "action.close": "Tutup",
    "action.back": "Kembali",
    "action.connect": "Hubungkan",
    "action.connectDevice": "Hubungkan perangkat",
    "action.disconnect": "Putuskan",
    "action.install": "Pasang",
    "action.dismiss": "Abaikan",
    "action.dismissUpdate": "Abaikan pembaruan",
    "action.openApp": "Buka aplikasi",
    "action.openAppTitle": "Buka Xiaomi Earbuds",
    "action.mute": "Bisukan",
    "action.settings": "Pengaturan",

    "status.connected": "Terhubung",
    "status.connectedLower": "terhubung",
    "status.connecting": "Menghubungkan…",
    "status.notConnected": "Tidak terhubung",
    "status.disconnected": "Terputus: {reason}",
    "status.unknownModel": "Model tidak dikenal",
    "status.scanning": "Memindai…",
    "status.noBuds": "Earbud tidak ditemukan — bangunkan earbud lalu coba lagi",
    "status.scanFailed": "Pemindaian gagal: {error}",

    "battery.aria": "Baterai",
    "battery.left": "Kiri",
    "battery.right": "Kanan",
    "battery.case": "Case",

    "anc.title": "Kontrol kebisingan",
    "anc.off": "Mati",
    "anc.on": "Peredam kebisingan",
    "anc.onShort": "ANC",
    "anc.transparency": "Transparansi",

    "nav.eq": "Ekualizer",
    "nav.effects": "Efek audio",
    "nav.gestures": "Gestur",
    "setting.autostart": "Mulai bersama Windows",
    "setting.checkUpdates": "Periksa pembaruan",
    "setting.language": "Bahasa",
    "setting.languageDesc": "Pilih bahasa tampilan",
    "setting.langSystem": "Ikuti sistem",
    "setting.langEn": "English",
    "setting.langZh": "简体中文",
    "setting.langId": "Bahasa Indonesia",
    "setting.settingsFoot": "Perubahan bahasa langsung diterapkan di semua jendela dan baki sistem.",

    "update.available": "Pembaruan tersedia",
    "update.availableVer": "v{version} tersedia",
    "update.checking": "Memeriksa…",
    "update.upToDate": "v{version} · Terbaru",
    "update.checkFailed": "Tidak dapat memeriksa pembaruan",
    "update.downloading": "Mengunduh…",
    "update.downloadingPct": "Mengunduh… {pct}%",
    "update.downloadingUpdate": "Mengunduh pembaruan…",
    "update.downloadingUpdatePct": "Mengunduh pembaruan… {pct}%",
    "update.installing": "Memasang…",
    "update.installingUpdate": "Memasang pembaruan…",
    "update.launching": "Menjalankan pemasang…",
    "update.failed": "Pembaruan gagal",

    "eq.title": "Ekualizer",
    "eq.sub": "Pengaturan suara, diterapkan pada earbud",
    "eq.presets": "Preset",
    "eq.preset.21": "Seimbang",
    "eq.preset.6": "Treble",
    "eq.preset.5": "Bass",
    "eq.preset.1": "Suara",
    "eq.preset.7": "Volume",
    "eq.preset.10": "Kustom",
    "eq.customCurve": "Kurva kustom",
    "eq.aboutTitle": "Tentang",
    "eq.about":
      "Ekualizer berjalan langsung di earbud — pengaturan berlaku untuk semua yang Anda putar dan langsung tersinkron ke kedua earbud.",
    "eq.factBands": "10 band, 62 Hz – 16 kHz",
    "eq.factLive": "Perubahan langsung diterapkan",
    "eq.factPresetEmpty": "Preset: —",
    "eq.factPreset": "Preset: {name}",
    "eq.code": "kode {code}",

    "gestures.title": "Gestur",
    "gestures.sub": "Aksi setiap ketukan pada tiap earbud",
    "gestures.single": "Ketuk sekali",
    "gestures.double": "Ketuk dua kali",
    "gestures.triple": "Ketuk tiga kali",
    "gestures.long": "Tekan lama",
    "gestures.note": "Perubahan langsung dikirim ke earbud — coba saat musik diputar.",
    "gestures.notSet": "Belum diatur",
    "gestures.unknown": "Tidak dikenal ({code})",
    "gestures.act.0": "Asisten suara",
    "gestures.act.1": "Putar / jeda",
    "gestures.act.2": "Lagu sebelumnya",
    "gestures.act.3": "Lagu berikutnya",
    "gestures.act.4": "Perbesar volume",
    "gestures.act.5": "Perkecil volume",
    "gestures.act.6": "Kontrol kebisingan",
    "gestures.act.8": "Tidak ada",

    "effects.title": "Efek audio",
    "effects.sub": "Fitur pintar pada earbud Anda",
    "effects.dual": "Koneksi ganda",
    "effects.dualDesc": "Tetap terhubung ke dua perangkat sekaligus",
    "effects.adaptiveSound": "Suara adaptif",
    "effects.adaptiveSoundDesc": "Sesuaikan kontrol kebisingan otomatis dengan sekitar",
    "effects.autoAnswer": "Jawab otomatis",
    "effects.autoAnswerDesc": "Jawab panggilan saat earbud dipakai",
    "effects.adaptiveAnc": "ANC adaptif",
    "effects.adaptiveAncDesc": "Peredam kebisingan yang menyesuaikan dengan pasangan di telinga",
    "effects.customizedAnc": "ANC kustom",
    "effects.customizedAncDesc": "Sesuaikan peredam kebisingan dengan pendengaran Anda",
    "effects.strengthTitle": "Kekuatan efek",
    "effects.strengthAnc": "Peredam kebisingan",
    "effects.strengthTransparency": "Transparansi",

    "empty.title": "Tidak ada earbud terhubung",
    "empty.desc":
      "Buka tutup case earbud dan pastikan earbud menyala serta dalam jangkauan, lalu tambahkan di bawah.",

    "picker.foot":
      "Mendukung Redmi / Xiaomi Buds (3 Pro, 4, 5 Pro, 6, 8 …) — satu koneksi aktif dalam satu waktu.",

    "popup.volume": "Volume Windows",
  },
};

export function detectSystemLocale(): Locale {
  const candidates =
    navigator.languages && navigator.languages.length > 0
      ? navigator.languages
      : [navigator.language || "en"];
  for (const lang of candidates) {
    const lower = lang.toLowerCase();
    if (lower.startsWith("zh")) return "zh-CN";
    if (lower === "id" || lower.startsWith("id-")) return "id";
  }
  return "en";
}

export function getLocalePreference(): LocalePreference {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === "system" || saved === "en" || saved === "zh-CN" || saved === "id") {
      return saved;
    }
  } catch {
    /* ignore storage errors */
  }
  return "system";
}

export function resolveLocale(pref: LocalePreference): Locale {
  return pref === "system" ? detectSystemLocale() : pref;
}

let currentLocale: Locale = resolveLocale(getLocalePreference());
const listeners = new Set<(locale: Locale) => void>();

export function getLocale(): Locale {
  return currentLocale;
}

export function t(
  key: string,
  params?: Record<string, string | number>,
): string {
  const template = messages[currentLocale][key] ?? messages.en[key] ?? key;
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_, k) =>
    params[k] !== undefined ? String(params[k]) : `{${k}}`,
  );
}

export function applyTranslations(root: Document | HTMLElement = document) {
  if (root === document) {
    document.documentElement.lang = currentLocale;
  }
  root.querySelectorAll<HTMLElement>("[data-i18n]").forEach((el) => {
    const key = el.dataset.i18n;
    if (key) el.textContent = t(key);
  });
  root.querySelectorAll<HTMLElement>("[data-i18n-title]").forEach((el) => {
    const key = el.dataset.i18nTitle;
    if (key) el.setAttribute("title", t(key));
  });
  root
    .querySelectorAll<HTMLElement>("[data-i18n-aria-label]")
    .forEach((el) => {
      const key = el.dataset.i18nAriaLabel;
      if (key) el.setAttribute("aria-label", t(key));
    });
}

export function onLocaleChange(cb: (locale: Locale) => void): () => void {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

function notifyLocale(locale: Locale) {
  currentLocale = locale;
  applyTranslations();
  listeners.forEach((cb) => cb(locale));
}

export function setLocalePreference(pref: LocalePreference) {
  try {
    localStorage.setItem(STORAGE_KEY, pref);
  } catch {
    /* ignore storage errors */
  }
  const next = resolveLocale(pref);
  notifyLocale(next);
  void invoke("set_language", { lang: next }).catch(() => {
    /* ignore when running outside Tauri */
  });
  void emit("locale-changed", next).catch(() => {
    /* ignore when running outside Tauri */
  });
}

export function initI18n(onChanged?: (locale: Locale) => void) {
  if (onChanged) onLocaleChange(onChanged);
  currentLocale = resolveLocale(getLocalePreference());
  applyTranslations();

  // Sync initial resolved locale to Rust tray/window titles.
  void invoke("set_language", { lang: currentLocale }).catch(() => {
    /* ignore */
  });

  // Listen for locale changes emitted by another window (e.g. main -> popup).
  void listen<Locale>("locale-changed", (event) => {
    const next: Locale =
      event.payload === "zh-CN" || event.payload === "id" ? event.payload : "en";
    if (next !== currentLocale) {
      notifyLocale(next);
    }
  });
}
