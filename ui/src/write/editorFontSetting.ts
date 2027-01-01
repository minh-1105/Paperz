import { useSyncExternalStore } from "react";

/** The LaTeX code editor's font size in px, apart from the interface zoom. */
export const EDITOR_FONT_KEY = "paperz.editorFontSize";
export const EDITOR_FONT_SIZES = [11, 12, 13, 13.5, 14, 15, 16, 18, 20] as const;
export const EDITOR_FONT_DEFAULT = 13.5;

/** The remembered size; the default for anything that is not one of the steps. */
export function loadEditorFontSize(storage: Storage = localStorage): number {
  let value = NaN;
  try {
    value = Number(storage.getItem(EDITOR_FONT_KEY) ?? EDITOR_FONT_DEFAULT);
  } catch {
    // Storage blocked: the default.
  }
  return (EDITOR_FONT_SIZES as readonly number[]).includes(value) ? value : EDITOR_FONT_DEFAULT;
}

let current = loadEditorFontSize();
const listeners = new Set<() => void>();

/** Changes the size, remembers it and tells every open editor. */
export function setEditorFontSize(size: number, storage: Storage = localStorage): void {
  current = size;
  try {
    storage.setItem(EDITOR_FONT_KEY, String(size));
  } catch {
    // Storage full or blocked: the size is only not remembered.
  }
  listeners.forEach((l) => l());
}

export function subscribeEditorFontSize(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useEditorFontSize(): { size: number; set: (size: number) => void } {
  const size = useSyncExternalStore(subscribeEditorFontSize, () => current);
  return { size, set: (value) => setEditorFontSize(value) };
}
