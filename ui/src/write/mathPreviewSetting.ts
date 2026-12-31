import { useSyncExternalStore } from "react";

/** Whether the editor previews the math at the cursor: off is "0", on otherwise (the default). */
export const MATH_PREVIEW_KEY = "paperz.mathPreview";

export function loadMathPreview(storage: Storage = localStorage): boolean {
  try {
    return storage.getItem(MATH_PREVIEW_KEY) !== "0";
  } catch {
    return true;
  }
}

let current = loadMathPreview();
const listeners = new Set<() => void>();

/** Turns the preview on or off, remembers it and tells every open editor. */
export function setMathPreview(on: boolean, storage: Storage = localStorage): void {
  current = on;
  try {
    storage.setItem(MATH_PREVIEW_KEY, on ? "1" : "0");
  } catch {
    // Storage full or blocked: the choice is only not remembered.
  }
  listeners.forEach((l) => l());
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

export function useMathPreview(): { on: boolean; set: (on: boolean) => void } {
  const on = useSyncExternalStore(subscribe, () => current);
  return { on, set: (value) => setMathPreview(value) };
}
