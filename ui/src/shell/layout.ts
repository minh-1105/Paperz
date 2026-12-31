/** The state of the workspace shell (spec §5.1), kept in one `localStorage` key. Loading
 *  never fails: a missing, corrupted or out-of-range value falls back field by field. */

export type Mode = "read" | "write";
export type PanelId = "library" | "contents" | "files" | "search" | "glossary" | "setAside";
export type Layout = "both" | "left" | "right";

export interface ShellState {
  mode: Mode;
  panel: PanelId;
  panelOpen: boolean;
  panelWidth: number;
  /** Width of the left pane in percent, per mode. */
  split: Record<Mode, number>;
  layout: Layout;
}

export const SHELL_KEY = "paperz.shell";
export const PANEL_MIN = 180;
export const PANEL_MAX = 420;
export const SPLIT_MIN = 20;
export const SPLIT_MAX = 80;

const PANEL_DEFAULT = 260;
const SPLIT_DEFAULT = 50;

export const DEFAULT_SHELL: ShellState = {
  mode: "read",
  panel: "contents",
  panelOpen: false,
  panelWidth: PANEL_DEFAULT,
  split: { read: SPLIT_DEFAULT, write: SPLIT_DEFAULT },
  layout: "both",
};

const clamp = (value: number, min: number, max: number, fallback: number) =>
  Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : fallback;

export function clampPanelWidth(px: number): number {
  return Math.round(clamp(px, PANEL_MIN, PANEL_MAX, PANEL_DEFAULT));
}

export function clampSplit(pct: number): number {
  return clamp(pct, SPLIT_MIN, SPLIT_MAX, SPLIT_DEFAULT);
}

/** The project's files stand in for the paper's contents in write mode, and back. */
export function panelForMode(panel: PanelId, mode: Mode): PanelId {
  if (mode === "write" && (panel === "contents" || panel === "setAside")) return "files";
  if (mode === "read" && panel === "files") return "contents";
  return panel;
}

function oneOf<T extends string>(value: unknown, options: readonly T[], fallback: T): T {
  return options.includes(value as T) ? (value as T) : fallback;
}

function num(value: unknown): number {
  return typeof value === "number" ? value : NaN;
}

export function loadShell(storage: Storage = localStorage): ShellState {
  let raw: unknown;
  try {
    raw = JSON.parse(storage.getItem(SHELL_KEY) ?? "null");
  } catch {
    return { ...DEFAULT_SHELL };
  }
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return { ...DEFAULT_SHELL };
  const v = raw as Record<string, unknown>;
  const split = typeof v.split === "object" && v.split !== null ? (v.split as Record<string, unknown>) : {};
  const mode = oneOf(v.mode, ["read", "write"] as const, DEFAULT_SHELL.mode);
  return {
    mode,
    panel: panelForMode(
      oneOf(
        v.panel,
        ["library", "contents", "files", "search", "glossary", "setAside"] as const,
        DEFAULT_SHELL.panel,
      ),
      mode,
    ),
    // The panel lies over the text: it starts closed, whatever was stored.
    panelOpen: false,
    panelWidth: clampPanelWidth(num(v.panelWidth)),
    split: { read: clampSplit(num(split.read)), write: clampSplit(num(split.write)) },
    layout: oneOf(v.layout, ["both", "left", "right"] as const, DEFAULT_SHELL.layout),
  };
}

export function saveShell(state: ShellState, storage: Storage = localStorage): void {
  try {
    storage.setItem(SHELL_KEY, JSON.stringify(state));
  } catch {
    // Storage full or blocked: the layout is only not remembered.
  }
}

/** How much room the app has, in CSS pixels (a zoomed interface has fewer): under 900 px one
 *  pane at a time, under 1100 px the side panel over the panes. */
export type Fit = "wide" | "medium" | "narrow";

export function fitFor(width: number): Fit {
  if (width < 900) return "narrow";
  if (width < 1100) return "medium";
  return "wide";
}

/** The layout shown: the chosen one, except that a narrow window shows one pane, the one
 *  picked while narrow (never stored), else the translation in read mode (`translationSide`)
 *  and the editor in write mode. */
export function shownLayout(
  chosen: Layout,
  fit: Fit,
  narrowPick: "left" | "right" | null,
  mode: Mode,
  translationSide: "left" | "right",
): Layout {
  if (fit !== "narrow") return chosen;
  if (narrowPick) return narrowPick;
  if (chosen !== "both") return chosen;
  return mode === "read" ? translationSide : "left";
}
