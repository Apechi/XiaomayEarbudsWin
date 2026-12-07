import { invoke } from "@tauri-apps/api/core";

export interface ModelMedia {
  poster: string | null;
  device_id: string | null;
}

const mediaCache = new Map<string, Promise<ModelMedia>>();

const NEUTRAL_HEADPHONE_SVG = `
  <div class="buds-placeholder" aria-hidden="true">
    <svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
      <path d="M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3" />
    </svg>
  </div>
`;

export function fetchModelMedia(
  modelOrName: string | null | undefined,
): Promise<ModelMedia> {
  const key = (modelOrName ?? "").trim();
  if (!key) {
    return Promise.resolve({ poster: null, device_id: null });
  }
  let cached = mediaCache.get(key);
  if (!cached) {
    cached = invoke<ModelMedia>("get_model_media", { model: key }).catch(() => ({
      poster: null,
      device_id: null,
    }));
    mediaCache.set(key, cached);
  }
  return cached;
}

export async function resolveModelPoster(
  modelOrName: string | null | undefined,
): Promise<string | null> {
  const media = await fetchModelMedia(modelOrName);
  return media.poster ?? null;
}

let activeHeroToken = 0;

export function stopHeroModelArt() {
  activeHeroToken += 1;
}

function renderImgSync(container: HTMLElement, src: string, alt: string) {
  const existing = container.querySelector<HTMLImageElement>("img.buds-art");
  if (existing && existing.src === src) return;
  container.innerHTML = "";
  const img = document.createElement("img");
  img.src = src;
  img.alt = alt;
  img.className = "buds-art";
  img.decoding = "sync";
  img.draggable = false;
  container.appendChild(img);
}

/**
 * Mounts the official transparent static product image into `.hero-art`.
 * When `directPoster` is provided from the connection event, paints synchronously
 * on the exact same tick as connection status & battery metrics (0ms delay).
 */
export async function mountHeroModelArt(
  container: HTMLElement,
  modelOrName: string | null | undefined,
  directPoster?: string | null,
) {
  stopHeroModelArt();
  const token = activeHeroToken;
  const alt = modelOrName || "Xiaomi Earbuds";

  if (directPoster) {
    renderImgSync(container, directPoster, alt);
    return;
  }

  container.innerHTML = "";
  const media = await fetchModelMedia(modelOrName);
  if (token !== activeHeroToken) return;

  if (media.poster) {
    renderImgSync(container, media.poster, alt);
  } else {
    container.innerHTML = NEUTRAL_HEADPHONE_SVG;
  }
}
