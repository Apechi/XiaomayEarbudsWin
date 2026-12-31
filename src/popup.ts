import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  createIcons,
  Ear,
  EarOff,
  ExternalLink,
  Headphones,
  Volume2,
  VolumeX,
  X,
} from "lucide";
import { initI18n, t } from "./i18n";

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

interface ConnState {
  connected: boolean;
  authenticated: boolean;
  model: string | null;
  state: DeviceState;
}

interface BudsEvent {
  event: "connected" | "authenticated" | "state_updated" | "disconnected";
  state?: DeviceState;
  reason?: string;
}

interface VolumeState {
  level: number;
  muted: boolean;
}

const $ = <T extends HTMLElement>(id: string): T =>
  document.getElementById(id) as T;

let conn: ConnState | null = null;
let volume: VolumeState = { level: 0, muted: false };
let draggingVolume = false;
let volumeTimer: number | undefined;

function renderIcons() {
  createIcons({
    icons: { Ear, EarOff, ExternalLink, Headphones, Volume2, VolumeX, X },
  });
}

function showError(message: string | null) {
  const el = $("popup-error");
  if (message) {
    el.textContent = message;
    el.classList.remove("hidden");
  } else {
    el.classList.add("hidden");
  }
}

function renderBattery(
  side: "left" | "right" | "case",
  value: number | null,
  charging: boolean,
) {
  const valueEl = $(`popup-batt-${side}`);
  const tile = valueEl.closest<HTMLElement>(".batt-tile");
  const bar = tile?.querySelector<HTMLElement>(".batt-bar span");
  if (value == null) {
    valueEl.textContent = "–";
    valueEl.classList.add("unknown");
    tile?.classList.remove("charging");
    if (bar) bar.style.width = "0%";
    return;
  }
  valueEl.textContent = charging ? `${value}% ⚡` : `${value}%`;
  valueEl.classList.remove("unknown");
  tile?.classList.toggle("charging", charging);
  if (bar) {
    bar.style.width = `${Math.max(0, Math.min(100, value))}%`;
    bar.classList.toggle("low", value <= 20);
  }
}

function renderConn(next: ConnState | null) {
  conn = next;
  const authenticated = next?.authenticated === true;
  $("popup-device").textContent = next?.model ?? "Xiaomi Earbuds";
  $("popup-status").textContent = authenticated
    ? t("status.connected")
    : next?.connected
      ? t("status.connecting")
      : t("status.notConnected");
  $("status-dot").classList.toggle("on", authenticated);

  const battery = next?.state.battery;
  renderBattery("left", battery?.left ?? null, battery?.left_charging ?? false);
  renderBattery("right", battery?.right ?? null, battery?.right_charging ?? false);
  renderBattery("case", battery?.case ?? null, battery?.case_charging ?? false);

  document
    .querySelectorAll<HTMLButtonElement>(".popup-anc .anc-btn")
    .forEach((button) => {
      const mode = Number(button.dataset.mode);
      button.disabled = !authenticated;
      button.classList.toggle(
        "active",
        authenticated && next?.state.anc_mode === mode,
      );
    });
}

function renderVolume() {
  const slider = $("volume-slider") as HTMLInputElement;
  const percent = Math.round(volume.level * 100);
  if (!draggingVolume) slider.value = String(percent);
  $("volume-pct").textContent = `${percent}%`;
  const mute = $("mute-btn");
  mute.classList.toggle("muted", volume.muted);
  mute.innerHTML = `<i data-lucide="${volume.muted ? "volume-x" : "volume-2"}"></i>`;
  renderIcons();
}

async function refreshConn() {
  try {
    renderConn(await invoke<ConnState>("connection_state"));
  } catch {
    /* the app is starting; the next event will settle it */
  }
}

async function refreshVolume() {
  try {
    volume = await invoke<VolumeState>("get_volume");
    if (!draggingVolume) renderVolume();
  } catch (error) {
    showError(String(error));
  }
}

async function refreshAutostart() {
  try {
    const enabled = await invoke<boolean>("get_autostart");
    ($("autostart-toggle") as HTMLInputElement).checked = enabled;
  } catch {
    /* registry read can fail; leave the toggle alone */
  }
}

window.addEventListener("DOMContentLoaded", () => {
  initI18n(() => {
    renderConn(conn);
  });
  renderIcons();

  $("popup-close").addEventListener("click", () => {
    void invoke("hide_popup");
  });

  $("open-app").addEventListener("click", () => {
    void invoke("show_main_window");
  });

  document.querySelectorAll<HTMLButtonElement>(".popup-anc .anc-btn").forEach(
    (button) => {
      button.addEventListener("click", async () => {
        const mode = Number(button.dataset.mode);
        try {
          await invoke("set_anc", { mode });
          if (conn) {
            conn.state.anc_mode = mode;
            renderConn(conn);
          }
        } catch (error) {
          showError(String(error));
        }
      });
    },
  );

  const slider = $("volume-slider") as HTMLInputElement;
  slider.addEventListener("pointerdown", () => {
    draggingVolume = true;
  });
  window.addEventListener("pointerup", () => {
    draggingVolume = false;
    void refreshVolume();
  });
  slider.addEventListener("input", () => {
    showError(null);
    const level = Number(slider.value) / 100;
    $("volume-pct").textContent = `${Math.round(level * 100)}%`;
    if (volume.muted) {
      volume.muted = false;
      void invoke("set_muted", { muted: false }).catch((error) =>
        showError(String(error)),
      );
      renderVolume();
    }
    clearTimeout(volumeTimer);
    volumeTimer = window.setTimeout(() => {
      void invoke("set_volume", { level })
        .then(() => {
          volume.level = level;
        })
        .catch((error) => showError(String(error)));
    }, 60);
  });

  $("mute-btn").addEventListener("click", async () => {
    const muted = !volume.muted;
    try {
      await invoke("set_muted", { muted });
      volume.muted = muted;
      renderVolume();
    } catch (error) {
      showError(String(error));
    }
  });

  $("autostart-toggle").addEventListener("change", async (event) => {
    const input = event.currentTarget as HTMLInputElement;
    try {
      await invoke("set_autostart", { enabled: input.checked });
      showError(null);
    } catch (error) {
      input.checked = !input.checked;
      showError(String(error));
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") void invoke("hide_popup");
  });

  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") {
      void refreshConn();
      void refreshVolume();
      void refreshAutostart();
    }
  });

  listen<BudsEvent>("buds-event", (event) => {
    const payload = event.payload;
    switch (payload.event) {
      case "connected":
        if (conn) {
          conn.connected = true;
          conn.authenticated = false;
        }
        renderConn(conn);
        break;
      case "authenticated":
        void refreshConn();
        break;
      case "state_updated":
        if (conn && payload.state) {
          conn.state = payload.state;
          conn.authenticated = true;
          renderConn(conn);
        }
        break;
      case "disconnected":
        renderConn(null);
        break;
    }
  });

  void refreshConn();
  void refreshVolume();
  void refreshAutostart();
  setInterval(() => {
    if (document.visibilityState === "visible") void refreshVolume();
  }, 1000);
});
