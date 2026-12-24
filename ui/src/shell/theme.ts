import { useSyncExternalStore } from "react";

/** The app's colours: `mono` (black and white, the default), `ivory` (warm paper) or
 *  `night` (dark, after Nord). Set as `data-theme` on `<html>`; `styles.css` holds each
 *  theme's tokens. PDF pages stay white in every theme. */

export const THEMES = ["mono", "ivory", "night"] as const;
export type Theme = (typeof THEMES)[number];
export const THEME_KEY = "paperz.theme";

export function loadTheme(storage: Storage = localStorage): Theme {
  let value: string | null = null;
  try {
    value = storage.getItem(THEME_KEY);
  } catch {
    // Storage blocked: the default.
  }
  return (THEMES as readonly string[]).includes(value ?? "") ? (value as Theme) : "mono";
}

/** Sets the theme on `root`; the default has no attribute, so its CSS is `:root` alone. */
export function applyTheme(theme: Theme, root: HTMLElement = document.documentElement): void {
  if (theme === "mono") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", theme);
}

let current = loadTheme();
const listeners = new Set<() => void>();

/** Applies `theme`, remembers it and tells every `useTheme`. */
export function setTheme(theme: Theme): void {
  current = theme;
  try {
    localStorage.setItem(THEME_KEY, theme);
  } catch {
    // Storage full or blocked: the theme is only not remembered.
  }
  applyTheme(theme);
  listeners.forEach((l) => l());
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

export function useTheme(): { theme: Theme; set: (theme: Theme) => void } {
  const theme = useSyncExternalStore(subscribe, () => current);
  return { theme, set: setTheme };
}
