import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { applyDomI18n, Lang, normalizeLang, presetLabel, t } from "./i18n";
import { resolveModelPoster } from "./modelArt";

interface FlyoutPayload {
  language: string;
  name: string;
  model: string | null;
  left: number | null;
  right: number | null;
  case: number | null;
  left_charging: boolean;
  right_charging: boolean;
  case_charging: boolean;
  anc_mode: number | null;
  connected: boolean;
  volume: number;
  muted: boolean;
  reverb_enabled: boolean;
  reverb_preset_id: string | null;
  poster?: string | null;
  mode: "auto" | "hover" | "pinned" | "docked";
  seq?: number;
}

interface DeviceState {
  battery: {
    left: number | null;
    right: number | null;
    case: number | null;
    left_charging: boolean;
    right_charging: boolean;
    case_charging: boolean;
  };
  anc_mode: number | null;
}

interface BudsEvent {
  event: "connected" | "authenticated" | "state_updated" | "disconnected";
  state?: DeviceState;
}

interface VolumeState {
  level: number;
  muted: boolean;
}

interface ApoConfig {
  enabled: boolean;
  preset_id: string | null;
}

const $ = <T extends HTMLElement>(id: string): T =>
  document.getElementById(id) as T;

let hideTimer: number | null = null;
let hovered = false;
let currentMode: "auto" | "hover" | "pinned" | "docked" = "auto";
let isConnected = false;
let currentLang: Lang = "en";
let lastReverbEnabled = false;
let lastReverbPresetId: string | null = null;
let lastDeviceName = "";

function clearHideTimer() {
  if (hideTimer !== null) {
    window.clearTimeout(hideTimer);
    hideTimer = null;
  }
}

function scheduleHide(ms: number) {
  clearHideTimer();
  if (hovered || currentMode === "pinned" || currentMode === "docked") return;
  hideTimer = window.setTimeout(() => {
    void invoke("hide_popup");
  }, ms);
}

function setBatt(id: string, val: number | null, charging: boolean) {
  const el = $(id);
  el.classList.remove("charging", "low");
  if (val === null || val === undefined) {
    el.textContent = "–";
    return;
  }
  el.textContent = charging ? `⚡${val}%` : `${val}%`;
  if (charging) {
    el.classList.add("charging");
  } else if (val <= 20) {
    el.classList.add("low");
  }
}

function setAncActive(mode: number | null, enabled: boolean) {
  document.querySelectorAll<HTMLButtonElement>(".anc-pill").forEach((btn) => {
    btn.disabled = !enabled;
    btn.classList.toggle(
      "active",
      enabled && mode !== null && Number(btn.dataset.mode) === mode,
    );
  });
}

function renderVolume(v: VolumeState) {
  const slider = $("v-slider") as HTMLInputElement;
  slider.value = String(v.level);
  $("v-val").textContent = String(v.level);
  const muteBtn = $("v-mute");
  muteBtn.classList.toggle("muted", v.muted || v.level === 0);
  muteBtn.textContent =
    v.muted || v.level === 0 ? "🔇" : v.level < 40 ? "🔉" : "🔊";
}

function renderReverb() {
  $("fx-toggle").classList.toggle("active", lastReverbEnabled);
  $("fx-label").textContent = lastReverbEnabled
    ? presetLabel(currentLang, lastReverbPresetId)
    : t(currentLang, "off");
}

function applyLanguage(lang: Lang) {
  currentLang = lang;
  applyDomI18n(lang);
  $("p-name").textContent = lastDeviceName || t(lang, "no_earbuds");
  renderReverb();
}

function render(p: FlyoutPayload) {
  currentMode = p.mode;
  isConnected = p.connected;
  lastDeviceName = p.name || p.model || "";
  lastReverbEnabled = p.reverb_enabled;
  lastReverbPresetId = p.reverb_preset_id;

  applyLanguage(normalizeLang(p.language));
  const modelKey = p.model || p.name;
  const artImg = document.getElementById("p-art-img") as HTMLImageElement | null;
  const artFallback = document.getElementById("p-art-fallback");
  const applyPoster = (url: string | null) => {
    if (!artImg) return;
    if (url) {
      artImg.src = url;
      artImg.style.display = "block";
      if (artFallback) artFallback.style.display = "none";
    } else {
      artImg.removeAttribute("src");
      artImg.style.display = "none";
      if (artFallback) artFallback.style.display = "block";
    }
  };
  if (p.poster) {
    applyPoster(p.poster);
  } else if (modelKey) {
    void resolveModelPoster(modelKey).then(applyPoster);
  } else {
    applyPoster(null);
  }
  $("p-dot").classList.toggle("on", p.connected);
  setBatt("p-left", p.left, p.left_charging);
  setBatt("p-right", p.right, p.right_charging);
  setBatt("p-case", p.case, p.case_charging);
  setAncActive(p.anc_mode, p.connected);
  renderVolume({ level: p.volume, muted: p.muted });

  if (p.mode === "auto") {
    scheduleHide(4500);
  } else if (p.mode === "hover") {
    scheduleHide(2200);
  } else {
    clearHideTimer();
  }
}

window.addEventListener("DOMContentLoaded", () => {
  const card = $("flyout-card");
  card.addEventListener("mouseenter", () => {
    hovered = true;
    clearHideTimer();
  });
  card.addEventListener("mouseleave", () => {
    hovered = false;
    if (currentMode === "hover") {
      scheduleHide(420);
    } else if (currentMode === "auto") {
      scheduleHide(1800);
    }
  });

  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") void invoke("hide_popup");
  });

  const openMain = () => void invoke("show_main_window");
  $("open-art").addEventListener("click", openMain);
  $("open-main").addEventListener("click", openMain);
  $("p-open").addEventListener("click", openMain);
  $("p-close").addEventListener("click", () => void invoke("hide_popup"));

  document.querySelectorAll<HTMLButtonElement>(".anc-pill").forEach((btn) => {
    btn.addEventListener("click", async () => {
      if (!isConnected) return;
      const mode = Number(btn.dataset.mode);
      setAncActive(mode, true);
      try {
        await invoke("set_anc", { mode });
      } catch {
        /* ignore */
      }
    });
  });

  const slider = $("v-slider") as HTMLInputElement;
  slider.addEventListener("input", () => {
    const level = Number(slider.value);
    $("v-val").textContent = String(level);
    void invoke<VolumeState>("set_volume", { level })
      .then(renderVolume)
      .catch(() => {});
  });

  $("v-mute").addEventListener("click", () => {
    void invoke<VolumeState>("toggle_mute")
      .then(renderVolume)
      .catch(() => {});
  });

  $("fx-toggle").addEventListener("click", async () => {
    const btn = $("fx-toggle") as HTMLButtonElement;
    try {
      const cfg = await invoke<ApoConfig>("toggle_reverb");
      btn.title = "";
      lastReverbEnabled = cfg.enabled;
      lastReverbPresetId = cfg.preset_id;
      renderReverb();
    } catch (err) {
      btn.title = String(err);
      console.error("toggle_reverb failed:", err);
      renderReverb();
    }
  });

  void listen<FlyoutPayload>("popup-data", (ev) => {
    render(ev.payload);
  });

  void listen<string>("lang-updated", (ev) => {
    applyLanguage(normalizeLang(ev.payload));
  });

  void listen<BudsEvent>("buds-event", (ev) => {
    const e = ev.payload;
    if (e.event === "state_updated" && e.state) {
      isConnected = true;
      $("p-dot").classList.add("on");
      setBatt("p-left", e.state.battery.left, e.state.battery.left_charging);
      setBatt("p-right", e.state.battery.right, e.state.battery.right_charging);
      setBatt("p-case", e.state.battery.case, e.state.battery.case_charging);
      setAncActive(e.state.anc_mode, true);
    } else if (e.event === "disconnected") {
      isConnected = false;
      lastDeviceName = "";
      $("p-dot").classList.remove("on");
      $("p-name").textContent = t(currentLang, "no_earbuds");
      setBatt("p-left", null, false);
      setBatt("p-right", null, false);
      setBatt("p-case", null, false);
      setAncActive(null, false);
    }
  });

  void listen<ApoConfig>("apo-updated", (ev) => {
    lastReverbEnabled = ev.payload.enabled;
    lastReverbPresetId = ev.payload.preset_id;
    renderReverb();
  });

  // Immediately pull current live state on webview cold-start so popup is always
  // 100% synchronized with the main window even if initial push events fired before boot.
  void invoke<FlyoutPayload>("get_popup_payload")
    .then(render)
    .catch(() => {});
});
