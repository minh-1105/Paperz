import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useSyncExternalStore } from "react";

/** The zoom of the whole interface, through the webview's own zoom: pages, text and layout
 *  scale together, the PDF is drawn sharp at the new pixel ratio, and the layout sees fewer
 *  CSS pixels (so a zoomed window adapts like a small one). The PDF's own zoom is separate. */

export const ZOOM_STEPS = [0.8, 0.9, 1, 1.1, 1.25] as const;
export const UI_ZOOM_KEY = "paperz.uiZoom";

export function loadUiZoom(storage: Storage = localStorage): number {
  let value = NaN;
  try {
    value = Number(storage.getItem(UI_ZOOM_KEY) ?? "1");
  } catch {
    // Storage blocked: 100 %.
  }
  return (ZOOM_STEPS as readonly number[]).includes(value) ? value : 1;
}

function saveUiZoom(zoom: number, storage: Storage = localStorage): void {
  try {
    storage.setItem(UI_ZOOM_KEY, String(zoom));
  } catch {
    // Storage full or blocked: the zoom is only not remembered.
  }
}

/** The step after `zoom` in direction `dir`, staying at the ends. */
export function stepUiZoom(zoom: number, dir: 1 | -1): number {
  const steps = ZOOM_STEPS as readonly number[];
  const at = steps.indexOf(zoom);
  const from = at === -1 ? steps.indexOf(1) : at;
  return steps[Math.min(steps.length - 1, Math.max(0, from + dir))] ?? 1;
}

/** Ctrl (⌘) with = or + : 1, with - : -1, with 0 : 0 (back to 100 %); the number pad too.
 *  Anything else, or with Alt, is not a zoom key. */
export function zoomKey(e: KeyboardEvent): 1 | -1 | 0 | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  if (e.key === "=" || e.key === "+" || e.code === "NumpadAdd") return 1;
  if (e.key === "-" || e.code === "NumpadSubtract") return -1;
  if (e.key === "0" || e.code === "Numpad0") return 0;
  return null;
}

/** Sets the webview's zoom; outside the app (tests, a browser) there is none to set. */
export async function applyUiZoom(zoom: number): Promise<void> {
  try {
    await getCurrentWebview().setZoom(zoom);
  } catch (e) {
    console.warn("interface zoom not applied", e);
  }
}

let current = loadUiZoom();
const listeners = new Set<() => void>();

/** Applies `zoom`, remembers it and tells every `useUiZoom`. */
export function setUiZoom(zoom: number): void {
  current = zoom;
  saveUiZoom(zoom);
  void applyUiZoom(zoom);
  listeners.forEach((l) => l());
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

export function useUiZoom(): { zoom: number; set: (zoom: number) => void } {
  const zoom = useSyncExternalStore(subscribe, () => current);
  return { zoom, set: setUiZoom };
}

/** Ctrl + = / − / 0 anywhere in the window, inputs and the editor included: they zoom the
 *  interface and type nothing. Caught first, so no other handler sees them. */
export function useZoomKeys(): void {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const dir = zoomKey(e);
      if (dir === null) return;
      e.preventDefault();
      e.stopPropagation();
      setUiZoom(dir === 0 ? 1 : stepUiZoom(current, dir));
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
}

/** Ctrl + wheel and touchpad pinches never zoom the page itself. WebView2's own zoom is on
 *  (src-tauri/tauri.windows.conf.json) only so that a pinch reaches the PDF view, which zooms
 *  its pages; elsewhere it would zoom the whole window behind the interface zoom's back. */
export function usePageZoomGuard(): void {
  useEffect(() => {
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey) e.preventDefault();
    };
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => window.removeEventListener("wheel", onWheel);
  }, []);
}
