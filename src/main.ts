import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { applyDomI18n, Lang, normalizeLang, presetLabel, t } from "./i18n";
import { mountHeroModelArt, stopHeroModelArt } from "./modelArt";
import {
  createIcons,
  Plus,
  X,
  ArrowLeft,
  ChevronRight,
  Ear,
  EarOff,
  Headphones,
  Zap,
  Hand,
  AudioLines,
  BluetoothOff,
  BluetoothSearching,
  LoaderCircle,
  Activity,
  Check,
  MousePointerClick,
  Copy,
  Layers,
  Timer,
  Sparkles,
  Link,
  Brain,
  PhoneCall,
  Waves,
  SlidersHorizontal,
  Settings,
  Disc3,
  FolderOpen,
  Bell,
  Languages,
  FileText,
  Volume2,
  VolumeX,
} from "lucide";

interface DiscoveredBuds {
  name: string;
  address: number;
  connected: boolean;
  paired: boolean;
  is_xiaomi: boolean;
  cod: number;
  model: string | null;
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
  firmware: string | null;
  anc_mode: number | null;
  wearing_detection: boolean | null;
  eq_preset: number | null;
  gestures: number[] | null;
  double_connection: boolean | null;
  adaptive_sound: boolean | null;
  auto_answer: boolean | null;
  adaptive_anc: boolean | null;
  customized_anc: boolean | null;
  effect_strength_anc: number | null;
  effect_strength_transparency: number | null;
}

interface BudsEvent {
  event: "connected" | "authenticated" | "state_updated" | "disconnected";
  state?: DeviceState;
  reason?: string;
}

const $ = <T extends HTMLElement>(id: string): T =>
  document.getElementById(id) as T;

let currentAnc: number | null = null;
let currentFirmware: string | null = null;
let currentModel: string | null = null;
let scanning = false;

function renderIcons() {
  createIcons({
    icons: {
      Plus,
      X,
      ArrowLeft,
      ChevronRight,
      Ear,
      EarOff,
      Headphones,
      Zap,
      Hand,
      AudioLines,
      BluetoothOff,
      BluetoothSearching,
      LoaderCircle,
      Activity,
      Check,
      MousePointerClick,
      Copy,
      Layers,
      Timer,
      Sparkles,
      Link,
      Brain,
      PhoneCall,
      Waves,
      SlidersHorizontal,
      Settings,
      Disc3,
      FolderOpen,
      Bell,
      Languages,
      FileText,
      Volume2,
      VolumeX,
    },
  });
}

function showError(msg: string | null) {
  const el = $("error");
  if (msg) {
    el.textContent = msg;
    el.classList.remove("hidden");
  } else {
    el.classList.add("hidden");
  }
}

function setHeader(name: string, subtitle: string) {
  $("device-name").textContent = name;
  $("subtitle-text").textContent = subtitle;
}

let isConnected = false;

const ALL_PAGES: PageName[] = [
  "main",
  "eq",
  "gestures",
  "effects",
  "global-fx",
  "settings",
];

function setView(connected: boolean) {
  isConnected = connected;
  const onGlobalPage =
    currentPage === "global-fx" || currentPage === "settings";
  if (connected) {
    if (currentPage === null) showPage("main");
  } else if (!onGlobalPage) {
    currentPage = null;
    for (const p of ALL_PAGES) {
      $(`view-${p}`).classList.add("hidden");
    }
  }
  $("picker-view").classList.toggle("hidden", connected || onGlobalPage);
}

/* ------------------------------ router ------------------------------ */

type PageName =
  | "main"
  | "eq"
  | "gestures"
  | "effects"
  | "global-fx"
  | "settings";

let currentPage: PageName | null = null;

function showPage(name: PageName) {
  currentPage = name;
  for (const p of ALL_PAGES) {
    $(`view-${p}`).classList.toggle("hidden", p !== name);
  }
  $("picker-view").classList.add("hidden");
  // Re-render icons in case the page contains icon placeholders.
  renderIcons();
}

function goBack() {
  if (isConnected) {
    showPage("main");
  } else {
    currentPage = null;
    for (const p of ALL_PAGES) {
      $(`view-${p}`).classList.add("hidden");
    }
    $("picker-view").classList.remove("hidden");
  }
}

const EQ_BANDS = [62, 125, 250, 500, 1000, 2000, 4000, 8000, 12000, 16000];

function bandLabel(hz: number): string {
  return hz >= 1000 ? `${hz / 1000}k` : `${hz}`;
}

function buildEqBands() {
  const wrap = $("eq-bands");
  wrap.innerHTML = "";
  EQ_BANDS.forEach((hz, i) => {
    const cell = document.createElement("div");
    cell.className = "eq-band";
    cell.innerHTML = `
      <span class="band-val" id="eq-val-${i}">0</span>
      <input type="range" min="-6" max="6" step="1" value="0" data-band="${i}" />
      <span class="band-freq">${bandLabel(hz)}</span>`;
    wrap.appendChild(cell);
  });
  wrap.querySelectorAll<HTMLInputElement>("input").forEach((inp) => {
    inp.addEventListener("input", () => {
      const v = $(`eq-val-${inp.dataset.band}`);
      if (v) v.textContent = inp.value;
      updateEqPreview();
    });
    inp.addEventListener("change", () => void sendEqCurve());
  });
  updateEqPreview();
}

function updateEqPreview() {
  const line = $("eq-preview-line");
  if (!line) return;
  const inputs = Array.from(
    document.querySelectorAll<HTMLInputElement>("#eq-bands input"),
  );
  const pts = inputs
    .map((inp, i) => {
      const x = (i / (inputs.length - 1)) * 300;
      const y = 40 - (Number(inp.value) / 6) * 34;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  line.setAttribute("points", pts);
}

let currentEqPreset: number | null = null;

function eqPresetLabel(preset: number): string {
  switch (preset) {
    case 21:
      return t(currentLang, "eq_balanced");
    case 6:
      return t(currentLang, "eq_treble");
    case 5:
      return t(currentLang, "eq_bass");
    case 1:
      return t(currentLang, "eq_voice");
    case 7:
      return t(currentLang, "eq_volume");
    case 10:
      return t(currentLang, "eq_custom");
    default:
      return `#${preset}`;
  }
}

function setEqStateFact(preset: number | null) {
  currentEqPreset = preset;
  const el = $("eq-state-fact");
  if (!el) return;
  el.textContent =
    preset === null
      ? `${t(currentLang, "preset_prefix")}: –`
      : `${t(currentLang, "preset_prefix")}: ${eqPresetLabel(preset)}`;
}

async function sendEqCurve() {
  const bands = EQ_BANDS.map((_, i) => {
    const inp = document.querySelector<HTMLInputElement>(
      `input[data-band="${i}"]`,
    );
    return Number(inp?.value ?? 0);
  });
  try {
    await invoke("set_eq_curve", { bands });
    setEqChip(10); // custom
  } catch (e) {
    showError(String(e));
  }
}

function setEqChip(preset: number | null) {
  document
    .querySelectorAll<HTMLButtonElement>("#view-eq .chip[data-preset]")
    .forEach((chip) => {
      chip.classList.toggle(
        "active",
        preset !== null && Number(chip.dataset.preset) === preset,
      );
    });
  // The custom curve panel shows only for the Custom preset.
  $("eq-panel").classList.toggle("hidden", preset !== 10);
  setEqStateFact(preset);
  if (preset === 10) updateEqPreview();
}

function highlightAnc() {
  document.querySelectorAll<HTMLButtonElement>(".anc-btn").forEach((btn) => {
    const isActive = Number(btn.dataset.mode) === currentAnc;
    const wasActive = btn.classList.contains("active");
    btn.classList.toggle("active", isActive);

    // Bump the circle when it becomes the active mode.
    if (isActive && !wasActive) {
      const circle = btn.querySelector<HTMLElement>(".anc-circle");
      if (circle) {
        circle.classList.remove("bump");
        void circle.offsetWidth; // restart the animation
        circle.classList.add("bump");
        circle.addEventListener(
          "animationend",
          () => circle.classList.remove("bump"),
          { once: true },
        );
      }
    }
  });
}

function renderBattery(
  side: "left" | "right" | "case",
  level: number | null,
  charging: boolean,
) {
  const pct = $(`batt-${side}`);
  const batt = document.querySelector<HTMLElement>(`[data-batt="${side}"]`);
  if (!batt || !pct) return;

  // The case slot only appears once the buds report the case battery
  // (they're docked); animate in/out on visibility changes.
  if (side === "case") {
    const caseSlot = document.getElementById("case-slot");
    const caseExtras = document.querySelectorAll<HTMLElement>(".case-extra");
    if (caseSlot) {
      const show = level !== null;
      const isVisible = caseSlot.classList.contains("visible");
      const isLeaving = caseSlot.classList.contains("leaving");
      if (show && !isVisible) {
        caseSlot.classList.remove("leaving");
        caseSlot.classList.add("visible");
        caseExtras.forEach((el) => {
          el.classList.remove("leaving");
          el.classList.add("visible");
        });
      } else if (!show && isVisible && !isLeaving) {
        caseSlot.classList.add("leaving");
        caseExtras.forEach((el) => el.classList.add("leaving"));
        const done = () => {
          caseExtras.forEach((el) => el.classList.remove("visible", "leaving"));
        };
        caseSlot.addEventListener("animationend", done, { once: true });
        setTimeout(done, 500); // safety net
      }
    }
  }

  if (level === null) {
    pct.textContent = "–";
    pct.classList.add("unknown");
    batt.classList.remove("charging");
    const fill = batt.querySelector<HTMLElement>(".battery-fill");
    if (fill) fill.style.width = "0%";
    return;
  }
  pct.textContent = `${level}%`;
  pct.classList.remove("unknown");
  batt.classList.toggle("charging", charging);
  const fill = batt.querySelector<HTMLElement>(".battery-fill");
  if (fill) {
    fill.style.width = `${level}%`;
    fill.classList.toggle("low", level <= 20 && !charging);
  }
}

function renderHeroStatus() {
  let status = t(currentLang, "connected");
  if (currentFirmware) status += ` · v${currentFirmware}`;
  $("hero-status").textContent = status;
}

/* ---------------------------- gestures ----------------------------- */

// Interaction type bytes (protocol constants).
const G_SINGLE = 4,
  G_DOUBLE = 1,
  G_TRIPLE = 2,
  G_LONG = 3;

// Action values for the Buds 8 family.
const TAP_ACTION_IDS = [8, 1, 2, 3, 4, 5];
const LONG_ACTION_IDS = [8, 6, 0];
let lastGestureValues: number[] | null = null;

function actionLabel(id: number): string {
  return t(currentLang, `act_${id}`);
}

function closeAllGestureMenus() {
  document.querySelectorAll<HTMLElement>(".g-picker.open").forEach((p) => {
    p.classList.remove("open");
  });
}

function setPickerValue(picker: HTMLElement, value: number) {
  picker.dataset.value = String(value);
  const label = picker.querySelector<HTMLElement>(".g-trigger-label");
  if (label) label.textContent = actionLabel(value);
  picker.querySelectorAll<HTMLButtonElement>(".g-option").forEach((opt) => {
    opt.classList.toggle("active", Number(opt.dataset.val) === value);
  });
}

function fillGestureSelects() {
  document.querySelectorAll<HTMLElement>(".g-picker").forEach((picker) => {
    const interaction = Number(
      picker.closest<HTMLElement>(".gesture-tile")!.dataset.interaction,
    );
    const actions = interaction === G_LONG ? LONG_ACTION_IDS : TAP_ACTION_IDS;
    const currentVal = Number(picker.dataset.value ?? actions[0]);

    picker.innerHTML = `
      <button type="button" class="g-trigger">
        <span class="g-trigger-label">${actionLabel(currentVal)}</span>
        <span class="g-caret">▾</span>
      </button>
      <div class="g-menu">
        ${actions
          .map(
            (v) =>
              `<button type="button" class="g-option${v === currentVal ? " active" : ""}" data-val="${v}">${actionLabel(v)}</button>`,
          )
          .join("")}
      </div>`;
    picker.dataset.value = String(currentVal);

    picker.querySelector<HTMLButtonElement>(".g-trigger")!.addEventListener("click", (e) => {
      e.stopPropagation();
      const wasOpen = picker.classList.contains("open");
      closeAllGestureMenus();
      if (!wasOpen) picker.classList.add("open");
    });

    picker.querySelectorAll<HTMLButtonElement>(".g-option").forEach((opt) => {
      opt.addEventListener("click", async (e) => {
        e.stopPropagation();
        const val = Number(opt.dataset.val);
        setPickerValue(picker, val);
        closeAllGestureMenus();
        try {
          await invoke("set_gesture", {
            interaction,
            left: picker.dataset.side === "left",
            value: val,
          });
        } catch (err) {
          showError(String(err));
        }
      });
    });
  });

  if (!document.body.dataset.gMenuBound) {
    document.body.dataset.gMenuBound = "1";
    document.addEventListener("click", closeAllGestureMenus);
  }
}

function renderGestures(g: number[] | null) {
  if (!g || g.length !== 8) return;
  lastGestureValues = g;
  const map: Record<number, number[]> = {
    [G_SINGLE]: [g[0], g[1]],
    [G_DOUBLE]: [g[2], g[3]],
    [G_TRIPLE]: [g[4], g[5]],
    [G_LONG]: [g[6], g[7]],
  };
  document.querySelectorAll<HTMLElement>(".g-picker").forEach((picker) => {
    const interaction = Number(
      picker.closest<HTMLElement>(".gesture-tile")!.dataset.interaction,
    );
    const pair = map[interaction];
    if (pair) {
      setPickerValue(
        picker,
        picker.dataset.side === "left" ? pair[0] : pair[1],
      );
    }
  });
}

/* -------------------------- audio effects --------------------------- */

// Toggle element id -> SET_CONFIG id (shared across the Buds 8 family;
// unsupported options are auto-disabled by the probe).
const EFFECT_TOGGLES: [string, number][] = [
  ["tg-double-connection", 0x04],
  ["tg-adaptive-sound", 0x29],
  ["tg-auto-answer", 0x03],
  ["tg-adaptive-anc", 0x25],
  ["tg-customized-anc", 0x3b],
];

function setToggle(id: string, value: boolean | null) {
  const el = document.getElementById(id) as HTMLInputElement | null;
  if (!el) return;
  // Always keep every toggle enabled and interactive across all models.
  el.disabled = false;
  el.closest(".effect-tile")?.classList.remove("unsupported");
  if (value !== null) {
    el.checked = value;
  }
}

function setStrength(id: string, valId: string, value: number | null) {
  const inp = document.getElementById(id) as HTMLInputElement | null;
  const val = $(valId);
  if (!inp || !val) return;
  inp.disabled = false;
  if (value !== null) {
    inp.value = String(value);
    val.textContent = String(value);
  }
}

function renderEffects(state: DeviceState) {
  for (const [id, configId] of EFFECT_TOGGLES) {
    const value =
      configId === 0x04
        ? state.double_connection
        : configId === 0x29
          ? state.adaptive_sound
          : configId === 0x03
            ? state.auto_answer
            : configId === 0x25
              ? state.adaptive_anc
              : state.customized_anc;
    setToggle(id, value);
  }
  setToggle("tg-wearing-detection", state.wearing_detection);
  setStrength("strength-anc", "strength-anc-val", state.effect_strength_anc);
  setStrength(
    "strength-transparency",
    "strength-transparency-val",
    state.effect_strength_transparency,
  );
}

function wireEffects() {
  for (const [id, configId] of EFFECT_TOGGLES) {
    document.getElementById(id)?.addEventListener("change", async (e) => {
      const checked = (e.currentTarget as HTMLInputElement).checked;
      try {
        await invoke("set_bool_config", { configId, value: checked });
      } catch (err) {
        showError(String(err));
      }
    });
  }
  document
    .getElementById("tg-wearing-detection")
    ?.addEventListener("change", async (e) => {
      const enabled = (e.currentTarget as HTMLInputElement).checked;
      try {
        await invoke("set_ear_detection", { enabled });
      } catch (err) {
        showError(String(err));
      }
    });
  for (const [id, target, valId] of [
    ["strength-anc", 1, "strength-anc-val"],
    ["strength-transparency", 2, "strength-transparency-val"],
  ] as [string, number, string][]) {
    document.getElementById(id)?.addEventListener("change", async (e) => {
      const mode = Number((e.currentTarget as HTMLInputElement).value);
      $(valId).textContent = String(mode);
      try {
        await invoke("set_strength", { target, mode });
      } catch (err) {
        showError(String(err));
      }
    });
  }
  document.getElementById("find-left-btn")?.addEventListener("click", () => {
    void invoke("find_earbuds", { start: true, target: 1 }).catch((err) =>
      showError(String(err)),
    );
  });
  document.getElementById("find-right-btn")?.addEventListener("click", () => {
    void invoke("find_earbuds", { start: true, target: 2 }).catch((err) =>
      showError(String(err)),
    );
  });
  document.getElementById("find-stop-btn")?.addEventListener("click", () => {
    void invoke("find_earbuds", { start: false, target: 3 }).catch((err) =>
      showError(String(err)),
    );
  });
}

function renderState(state: DeviceState) {
  renderBattery("left", state.battery.left, state.battery.left_charging);
  renderBattery("right", state.battery.right, state.battery.right_charging);
  renderBattery("case", state.battery.case, state.battery.case_charging);

  currentFirmware = state.firmware;
  renderHeroStatus();
  if (state.firmware) {
    $("eq-note").textContent = ""; // reserved; could show preset later
  }

  if (state.anc_mode !== null && state.anc_mode !== currentAnc) {
    currentAnc = state.anc_mode;
    highlightAnc();
  }
  if (state.eq_preset !== null && state.eq_preset !== undefined) {
    setEqChip(state.eq_preset);
  }
  if (state.gestures) {
    renderGestures(state.gestures);
  }
  renderEffects(state);
}

let lastMountedHeroModel: string | null = null;
let currentPoster: string | null = null;

function setConnected(
  model: string | null,
  subtitle?: string,
  poster?: string | null,
) {
  showError(null);
  if (model) currentModel = model;
  if (poster !== undefined) currentPoster = poster;
  const activeModel = currentModel;
  setHeader(
    activeModel ?? t(currentLang, "app_title"),
    subtitle ?? t(currentLang, "connected"),
  );
  const heroArt = document.querySelector<HTMLElement>(".hero-art");
  const modelKey = `${(activeModel ?? "").trim()}|${currentPoster ?? ""}`;
  if (heroArt && (activeModel || currentPoster) && lastMountedHeroModel !== modelKey) {
    lastMountedHeroModel = modelKey;
    void mountHeroModelArt(heroArt, activeModel, currentPoster);
  }
  setView(true);
}

function setDisconnected() {
  currentAnc = null;
  currentFirmware = null;
  currentModel = null;
  currentPoster = null;
  lastMountedHeroModel = null;
  stopHeroModelArt();
  const heroArt = document.querySelector<HTMLElement>(".hero-art");
  if (heroArt) heroArt.innerHTML = "";
  setHeader(t(currentLang, "app_title"), "");
  setView(false);
}

/* ------------------------------ picker ------------------------------ */

function openPicker() {
  $("picker-overlay").classList.remove("hidden");
  void scan(false);
}

function closePicker() {
  $("picker-overlay").classList.add("hidden");
}

async function scan(liveInquiry = false) {
  if (scanning) return;
  scanning = true;
  const btn = $("scan-btn") as HTMLButtonElement;
  const nearbyBtn = $("scan-nearby-btn") as HTMLButtonElement | null;
  btn.disabled = true;
  if (nearbyBtn) nearbyBtn.disabled = true;
  showError(null);

  const list = $("device-list");
  list.innerHTML = `
    <div class="picker-hint">
      <i data-lucide="loader-circle" class="spin"></i> ${t(currentLang, "scanning")}
    </div>`;
  renderIcons();

  try {
    const devices: DiscoveredBuds[] = await invoke("scan_buds", {
      liveInquiry,
    });
    if (devices.length === 0) {
      list.innerHTML = `<div class="picker-hint">${t(currentLang, "no_earbuds")}</div>`;
    } else {
      list.innerHTML = "";
      for (const d of devices) {
        const item = document.createElement("div");
        item.className = "device-item";
        const typeLabel = d.is_xiaomi
          ? (d.model ?? "Xiaomi / Redmi")
          : t(currentLang, "generic_audio");
        const stateLabel = d.connected
          ? t(currentLang, "connected")
          : d.paired
            ? t(currentLang, "paired")
            : t(currentLang, "unpaired");
        const btnText = d.paired
          ? t(currentLang, "connect")
          : t(currentLang, "pair_connect");
        const iconSpan = document.createElement("span");
        iconSpan.className = "list-icon";
        const iconEl = document.createElement("i");
        iconEl.setAttribute("data-lucide", "bluetooth-searching");
        iconSpan.appendChild(iconEl);

        const nameBox = document.createElement("div");
        nameBox.className = "device-name";
        const titleDiv = document.createElement("div");
        titleDiv.textContent = d.name;
        const subDiv = document.createElement("div");
        subDiv.className = "device-sub";
        subDiv.textContent = `${typeLabel} · ${stateLabel}`;
        nameBox.appendChild(titleDiv);
        nameBox.appendChild(subDiv);

        const connectBtn = document.createElement("button");
        connectBtn.className = "connect-btn";
        connectBtn.textContent = btnText;

        item.appendChild(iconSpan);
        item.appendChild(nameBox);
        item.appendChild(connectBtn);
        connectBtn.addEventListener("click", async (e) => {
          const b = e.currentTarget as HTMLButtonElement;
          b.disabled = true;
          b.textContent = "…";
          showError(null);
          setHeader(d.name, t(currentLang, "connecting"));
          try {
            await invoke("connect_buds", {
              address: d.address,
              name: d.name,
              isXiaomi: d.is_xiaomi,
            });
            closePicker();
            void refreshState();
          } catch (err) {
            showError(String(err));
            b.disabled = false;
            b.textContent = btnText;
          }
        });
        list.appendChild(item);
      }
      renderIcons();
    }
  } catch (e) {
    list.textContent = "";
    const hint = document.createElement("div");
    hint.className = "picker-hint";
    hint.textContent = `${t(currentLang, "err_scan")}: ${String(e)}`;
    list.appendChild(hint);
  } finally {
    btn.disabled = false;
    if (nearbyBtn) nearbyBtn.disabled = false;
    scanning = false;
  }
}

async function refreshState() {
  try {
    const s = await invoke<{
      connected: boolean;
      authenticated: boolean;
      model: string | null;
      state: DeviceState;
    }>("connection_state");
    if (s.authenticated) {
      setConnected(s.model);
      renderState(s.state);
    } else if (s.connected) {
      setConnected(s.model, t(currentLang, "connecting"));
    } else {
      setView(false);
    }
  } catch {
    /* ignore */
  }
}

window.addEventListener("DOMContentLoaded", () => {
  renderIcons();

  $("scan-btn").addEventListener("click", openPicker);
  $("empty-scan-btn").addEventListener("click", openPicker);
  $("scan-nearby-btn").addEventListener("click", () => void scan(true));
  $("picker-close").addEventListener("click", closePicker);
  document
    .querySelector(".overlay-backdrop")
    ?.addEventListener("click", closePicker);

  // Page navigation.
  $("open-global-fx-btn").addEventListener("click", () => {
    showPage("global-fx");
    void loadAppSettingsAndApo();
  });
  $("open-settings-btn").addEventListener("click", () => {
    showPage("settings");
    void loadAppSettingsAndApo();
  });
  document.querySelectorAll<HTMLButtonElement>(".nav-global-fx").forEach((btn) => {
    btn.addEventListener("click", () => {
      showPage("global-fx");
      void loadAppSettingsAndApo();
    });
  });
  document.querySelectorAll<HTMLButtonElement>(".nav-eq").forEach((btn) => {
    btn.addEventListener("click", () => showPage("eq"));
  });
  document.querySelectorAll<HTMLButtonElement>(".nav-gestures").forEach((btn) => {
    btn.addEventListener("click", () => showPage("gestures"));
  });
  document.querySelectorAll<HTMLButtonElement>(".nav-effects").forEach((btn) => {
    btn.addEventListener("click", () => showPage("effects"));
  });
  document.querySelectorAll<HTMLButtonElement>(".back-btn").forEach((btn) => {
    btn.addEventListener("click", () => goBack());
  });

  document.querySelectorAll<HTMLButtonElement>(".anc-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const mode = Number(btn.dataset.mode);
      try {
        await invoke("set_anc", { mode });
        currentAnc = mode;
        highlightAnc();
      } catch (e) {
        showError(String(e));
      }
    });
  });

  document
    .querySelectorAll<HTMLButtonElement>("#view-eq .chip[data-preset]")
    .forEach((chip) => {
      chip.addEventListener("click", async () => {
        const preset = Number(chip.dataset.preset);
        // Clicking the already-active Custom chip just toggles the panel.
        if (preset === 10 && chip.classList.contains("active")) {
          $("eq-panel").classList.toggle("hidden");
          return;
        }
        try {
          await invoke("set_eq_preset", { preset });
          setEqChip(preset);
        } catch (e) {
          showError(String(e));
        }
      });
    });

  buildEqBands();
  fillGestureSelects();
  wireEffects();
  wireMainVolume();
  wireGlobalFx();
  wireAppSettings();
  renderLangToggle(currentLang);
  applyAppLanguage(currentLang);
  void loadAppSettingsAndApo();
  void refreshMainVolume();

  $("disconnect-item").addEventListener("click", async () => {
    try {
      await invoke("disconnect_buds");
    } catch (e) {
      showError(String(e));
    }
  });

  listen<{ model: string; poster: string | null }>("buds-model", (ev) => {
    currentModel = ev.payload.model;
    currentPoster = ev.payload.poster;
    if (isConnected) {
      setConnected(currentModel, undefined, currentPoster);
    }
  });

  listen<BudsEvent>("buds-event", async (ev) => {
    const e = ev.payload;
    switch (e.event) {
      case "connected":
        showError(null);
        $("hero-status").textContent = t(currentLang, "connecting");
        break;
      case "authenticated":
        showError(null);
        setConnected(currentModel, undefined, currentPoster);
        renderHeroStatus();
        if (!currentModel) {
          void refreshState();
        }
        break;
      case "state_updated":
        showError(null);
        if (e.state) renderState(e.state);
        break;
      case "disconnected":
        setDisconnected();
        if (
          e.reason &&
          e.reason !== "requested" &&
          e.reason !== "closed" &&
          !e.reason.includes("socket closed by device")
        ) {
          showError(`${t(currentLang, "err_disconnected")}: ${e.reason}`);
        }
        break;
    }
  });

  listen<ApoConfig>("apo-updated", (ev) => {
    currentApoCfg = ev.payload;
    renderApoUi();
  });

  listen<string>("navigate-page", (ev) => {
    if (ev.payload === "global-fx") {
      showPage("global-fx");
      void loadAppSettingsAndApo();
    } else if (ev.payload === "settings") {
      showPage("settings");
      void loadAppSettingsAndApo();
    }
  });

  window.addEventListener("focus", () => {
    void refreshState();
    void refreshMainVolume();
  });

  void refreshState();
  setInterval(() => {
    void refreshState();
    void refreshMainVolume();
  }, 2000);
});

/* -------------------- Global FX (Equalizer APO) --------------------- */

interface ReverbPreset {
  id: string;
  label: string;
  file_name: string;
  default_main_gain: number;
  default_send_gain: number;
}

interface ApoConfig {
  apo_dir: string;
  enabled: boolean;
  preset_id: string | null;
  custom_ir_path: string | null;
  main_gain_pct: number;
  send_gain_pct: number;
  preamp_db: number;
  device_scope: string;
}

interface ApoStatus {
  installed: boolean;
  apo_dir: string;
  config_writable: boolean;
  active_device_filter: string;
  presets: ReverbPreset[];
}

interface AppSettingsPayload {
  app_version?: string;
  language: string;
  auto_start: boolean;
  start_minimized: boolean;
  auto_connect: boolean;
  show_popup: boolean;
  apo: ApoConfig;
}

const LANG_STORAGE_KEY = "xiaomibuds_lang";
let currentLang: Lang = (() => {
  try {
    const saved = window.localStorage.getItem(LANG_STORAGE_KEY);
    if (saved === "zh" || saved === "en") return saved;
  } catch {
    /* ignore */
  }
  return navigator.language.toLowerCase().startsWith("zh") ? "zh" : "en";
})();
let lastApoStatus: ApoStatus | null = null;

function applyAppLanguage(lang: Lang) {
  currentLang = lang;
  try {
    window.localStorage.setItem(LANG_STORAGE_KEY, lang);
  } catch {
    /* ignore */
  }
  applyDomI18n(lang);
  if (isConnected) {
    setHeader(currentModel ?? t(lang, "app_title"), t(lang, "connected"));
    renderHeroStatus();
  } else {
    setHeader(t(lang, "app_title"), "");
  }
  setEqStateFact(currentEqPreset);
  renderPickerStatus();
  fillGestureSelects();
  if (lastGestureValues) renderGestures(lastGestureValues);
  if (lastApoStatus) {
    renderApoStatus(lastApoStatus);
  } else {
    renderApoUi();
  }
}

let currentApoCfg: ApoConfig = {
  apo_dir: "",
  enabled: false,
  preset_id: null,
  custom_ir_path: null,
  main_gain_pct: 180,
  send_gain_pct: 80,
  preamp_db: -3.0,
  device_scope: "auto",
};
let reverbPresets: ReverbPreset[] = [];

function renderApoStatus(status: ApoStatus) {
  lastApoStatus = status;
  reverbPresets = status.presets;
  const badge = $("apo-status-badge");
  const installBar = document.getElementById("apo-install-bar");
  const configGrid = document.getElementById("apo-config-grid");
  const selectorBtn = document.getElementById("open-apo-selector-btn");

  if (status.installed && status.config_writable) {
    badge.textContent = `${t(currentLang, "ready")} · ${status.active_device_filter}`;
    badge.className = "status-badge ok";
  } else if (status.installed) {
    badge.textContent = t(currentLang, "read_only");
    badge.className = "status-badge warn";
  } else {
    badge.textContent = t(currentLang, "not_found");
    badge.className = "status-badge err";
  }

  installBar?.classList.toggle("hidden", status.installed);
  configGrid?.classList.toggle("hidden", !status.installed);
  selectorBtn?.classList.toggle("hidden", !status.installed);

  const list = $("reverb-preset-list");
  list.innerHTML = "";
  for (const p of reverbPresets) {
    const btn = document.createElement("button");
    btn.className = "chip reverb-chip";
    btn.dataset.presetId = p.id;
    btn.textContent = presetLabel(currentLang, p.id);
    btn.addEventListener("click", () => {
      if (currentApoCfg.preset_id === p.id && currentApoCfg.enabled) {
        currentApoCfg.enabled = false;
      } else {
        currentApoCfg.preset_id = p.id;
        currentApoCfg.enabled = true;
        currentApoCfg.main_gain_pct = p.default_main_gain;
        currentApoCfg.send_gain_pct = p.default_send_gain;
      }
      renderApoUi();
      void saveAndApplyApo();
    });
    list.appendChild(btn);
  }
  renderApoUi();
}

function renderApoUi() {
  ($("apo-dir-input") as HTMLInputElement).value = currentApoCfg.apo_dir;
  const activeScope = currentApoCfg.device_scope === "all" ? "all" : "auto";
  document
    .querySelectorAll<HTMLButtonElement>("#apo-scope-toggle .seg-opt")
    .forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.scope === activeScope);
    });
  ($("apo-enabled-toggle") as HTMLInputElement).checked = currentApoCfg.enabled;

  ($("apo-main-gain") as HTMLInputElement).value = String(currentApoCfg.main_gain_pct);
  $("apo-main-gain-val").textContent = `${currentApoCfg.main_gain_pct}%`;

  ($("apo-send-gain") as HTMLInputElement).value = String(currentApoCfg.send_gain_pct);
  $("apo-send-gain-val").textContent = `${currentApoCfg.send_gain_pct}%`;

  ($("apo-preamp") as HTMLInputElement).value = String(currentApoCfg.preamp_db);
  $("apo-preamp-val").textContent = `${currentApoCfg.preamp_db.toFixed(1)} dB`;

  $("reverb-sliders").classList.toggle("disabled-block", !currentApoCfg.enabled);

  document.querySelectorAll<HTMLButtonElement>(".reverb-chip").forEach((btn) => {
    const active =
      currentApoCfg.enabled && currentApoCfg.preset_id === btn.dataset.presetId;
    btn.classList.toggle("active", active);
  });

  const customLabel = $("custom-ir-label");
  if (currentApoCfg.custom_ir_path) {
    const parts = currentApoCfg.custom_ir_path.split(/[\\/]/);
    customLabel.textContent = parts[parts.length - 1] || currentApoCfg.custom_ir_path;
  } else {
    customLabel.textContent = "";
  }

  const note = document.getElementById("global-fx-note");
  if (note) {
    if (!currentApoCfg.enabled) {
      note.textContent = t(currentLang, "off");
    } else {
      note.textContent = presetLabel(currentLang, currentApoCfg.preset_id);
    }
  }
}

async function saveAndApplyApo() {
  showError(null);
  try {
    const status = await invoke<ApoStatus>("update_apo_config", {
      apoCfg: currentApoCfg,
    });
    renderApoStatus(status);
  } catch (e) {
    showError(`${t(currentLang, "err_reverb")}: ${String(e)}`);
  }
}

function wireGlobalFx() {
  $("apo-enabled-toggle").addEventListener("change", (e) => {
    currentApoCfg.enabled = (e.currentTarget as HTMLInputElement).checked;
    if (currentApoCfg.enabled && !currentApoCfg.preset_id) {
      currentApoCfg.preset_id = "s2_r4_bd";
    }
    renderApoUi();
    void saveAndApplyApo();
  });

  $("apo-dir-input").addEventListener("change", (e) => {
    currentApoCfg.apo_dir = (e.currentTarget as HTMLInputElement).value.trim();
    void saveAndApplyApo();
  });

  document
    .querySelectorAll<HTMLButtonElement>("#apo-scope-toggle .seg-opt")
    .forEach((btn) => {
      btn.addEventListener("click", () => {
        const next = btn.dataset.scope === "all" ? "all" : "auto";
        if (currentApoCfg.device_scope === next) return;
        currentApoCfg.device_scope = next;
        renderApoUi();
        void saveAndApplyApo();
      });
    });

  const bindRange = (
    id: string,
    onInput: (val: number) => void,
  ) => {
    const el = $(id) as HTMLInputElement;
    el.addEventListener("input", () => {
      onInput(Number(el.value));
      renderApoUi();
    });
    el.addEventListener("change", () => {
      onInput(Number(el.value));
      void saveAndApplyApo();
    });
  };

  bindRange("apo-main-gain", (v) => {
    currentApoCfg.main_gain_pct = Math.round(v);
  });
  bindRange("apo-send-gain", (v) => {
    currentApoCfg.send_gain_pct = Math.round(v);
  });
  bindRange("apo-preamp", (v) => {
    currentApoCfg.preamp_db = v;
  });

  $("pick-custom-ir-btn").addEventListener("click", async () => {
    try {
      const path = await invoke<string | null>("pick_custom_ir");
      if (path) {
        currentApoCfg.custom_ir_path = path;
        currentApoCfg.preset_id = "custom";
        currentApoCfg.enabled = true;
        renderApoUi();
        await saveAndApplyApo();
      }
    } catch (e) {
      showError(String(e));
    }
  });

  $("install-apo-btn").addEventListener("click", async () => {
    const btn = $("install-apo-btn") as HTMLButtonElement;
    btn.disabled = true;
    btn.textContent = t(currentLang, "installing_apo");
    try {
      await invoke<string>("install_apo");
    } catch (e) {
      showError(String(e));
    } finally {
      btn.disabled = false;
      btn.textContent = t(currentLang, "install_apo");
    }
  });

  $("redetect-apo-btn").addEventListener("click", async () => {
    try {
      const status = await invoke<ApoStatus>("redetect_apo");
      if (status.apo_dir) currentApoCfg.apo_dir = status.apo_dir;
      renderApoStatus(status);
    } catch (e) {
      showError(String(e));
    }
  });

  $("open-apo-selector-btn").addEventListener("click", async () => {
    try {
      await invoke("open_apo_device_selector");
    } catch (e) {
      showError(String(e));
    }
  });
}

/* -------------------------- Main Volume ----------------------------- */

interface VolumeState {
  level: number;
  muted: boolean;
}

let draggingMainVol = false;

function renderMainVolume(v: VolumeState) {
  if (!draggingMainVol) {
    ($("main-vol-slider") as HTMLInputElement).value = String(v.level);
  }
  $("main-vol-val").textContent = `${v.level}%`;
  const btn = $("main-vol-mute");
  const isMuted = v.muted || v.level === 0;
  btn.classList.toggle("muted", isMuted);
  btn.innerHTML = `<i data-lucide="${isMuted ? "volume-x" : "volume-2"}"></i>`;
  renderIcons();
}

async function refreshMainVolume() {
  if (draggingMainVol) return;
  try {
    const v = await invoke<VolumeState>("get_volume");
    renderMainVolume(v);
  } catch {
    /* ignore */
  }
}

function wireMainVolume() {
  const slider = $("main-vol-slider") as HTMLInputElement;
  slider.addEventListener("pointerdown", () => {
    draggingMainVol = true;
  });
  const endDrag = () => {
    draggingMainVol = false;
  };
  slider.addEventListener("pointerup", endDrag);
  slider.addEventListener("pointercancel", endDrag);
  slider.addEventListener("input", () => {
    const level = Number(slider.value);
    $("main-vol-val").textContent = `${level}%`;
    void invoke<VolumeState>("set_volume", { level })
      .then((v) => {
        $("main-vol-mute").classList.toggle("muted", v.muted || v.level === 0);
      })
      .catch(() => {});
  });
  slider.addEventListener("change", () => {
    draggingMainVol = false;
    void refreshMainVolume();
  });
  $("main-vol-mute").addEventListener("click", () => {
    void invoke<VolumeState>("toggle_mute")
      .then(renderMainVolume)
      .catch(() => {});
  });
}

/* -------------------------- App Settings ---------------------------- */

function renderLangToggle(lang: Lang) {
  document.querySelectorAll<HTMLButtonElement>("#set-language .seg-opt").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.lang === lang);
  });
}

function renderPickerStatus() {
  const autoOn = ($("set-auto-connect") as HTMLInputElement | null)?.checked ?? true;
  const pill = document.getElementById("picker-status-pill");
  const txt = document.getElementById("picker-status-text");
  if (pill) pill.classList.toggle("idle", !autoOn);
  if (txt) {
    txt.textContent = autoOn
      ? t(currentLang, "waiting_buds")
      : t(currentLang, "not_connected_hint");
  }
}

async function saveAppSettings() {
  showError(null);
  renderPickerStatus();
  try {
    await invoke("update_app_settings", {
      input: {
        language: currentLang,
        auto_start: ($("set-autostart") as HTMLInputElement).checked,
        start_minimized: ($("set-start-minimized") as HTMLInputElement).checked,
        auto_connect: ($("set-auto-connect") as HTMLInputElement).checked,
        show_popup: ($("set-show-popup") as HTMLInputElement).checked,
      },
    });
  } catch (e) {
    showError(`${t(currentLang, "err_settings")}: ${String(e)}`);
  }
}

function wireAppSettings() {
  document.querySelectorAll<HTMLButtonElement>("#set-language .seg-opt").forEach((btn) => {
    btn.addEventListener("click", () => {
      const lang = normalizeLang(btn.dataset.lang);
      if (lang === currentLang) return;
      renderLangToggle(lang);
      applyAppLanguage(lang);
      void saveAppSettings();
    });
  });

  for (const id of [
    "set-autostart",
    "set-start-minimized",
    "set-auto-connect",
    "set-show-popup",
  ]) {
    $(id).addEventListener("change", () => void saveAppSettings());
  }

  $("export-log-btn").addEventListener("click", async () => {
    const btn = $("export-log-btn") as HTMLButtonElement;
    btn.disabled = true;
    btn.textContent = "…";
    try {
      const path = await invoke<string>("export_diagnostics");
      btn.title = path;
      btn.textContent = t(currentLang, "exported_ok");
      window.setTimeout(() => {
        btn.textContent = t(currentLang, "export_btn");
      }, 2400);
    } catch (e) {
      showError(String(e));
      btn.textContent = t(currentLang, "export_btn");
    } finally {
      btn.disabled = false;
    }
  });
}

async function loadAppSettingsAndApo() {
  try {
    const [settings, apoStatus] = await Promise.all([
      invoke<AppSettingsPayload>("get_app_settings"),
      invoke<ApoStatus>("get_apo_status"),
    ]);
    const lang = normalizeLang(settings.language);
    if (settings.app_version) {
      const verText = `v${settings.app_version}`;
      const hv = document.getElementById("header-version");
      const sv = document.getElementById("settings-version");
      if (hv) hv.textContent = verText;
      if (sv) sv.textContent = verText;
    }
    renderLangToggle(lang);
    ($("set-autostart") as HTMLInputElement).checked = settings.auto_start;
    ($("set-start-minimized") as HTMLInputElement).checked =
      settings.start_minimized;
    ($("set-auto-connect") as HTMLInputElement).checked = settings.auto_connect;
    ($("set-show-popup") as HTMLInputElement).checked = settings.show_popup;
    currentApoCfg = settings.apo;
    if (!currentApoCfg.apo_dir && apoStatus.apo_dir) {
      currentApoCfg.apo_dir = apoStatus.apo_dir;
    }
    lastApoStatus = apoStatus;
    applyAppLanguage(lang);
  } catch {
    /* ignore */
  }
}
