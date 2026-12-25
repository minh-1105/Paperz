/** What was opened lately, newest first, for quick open. One `localStorage` key; an
 *  unreadable value or entry is dropped, never an error. */

export type RecentEntry =
  | { kind: "paper"; id: string }
  | { kind: "project"; id: string }
  /** `id` is the path in the project, parts separated by `/`. */
  | { kind: "file"; id: string; projectId: string };

export const RECENT_KEY = "paperz.recent";
export const RECENT_MAX = 20;

export function sameEntry(a: RecentEntry, b: RecentEntry): boolean {
  if (a.kind !== b.kind || a.id !== b.id) return false;
  return a.kind !== "file" || b.kind !== "file" || a.projectId === b.projectId;
}

const text = (v: unknown): v is string => typeof v === "string" && v !== "";

function entry(v: unknown): RecentEntry | null {
  if (typeof v !== "object" || v === null) return null;
  const r = v as Record<string, unknown>;
  if (!text(r.id)) return null;
  if (r.kind === "paper" || r.kind === "project") return { kind: r.kind, id: r.id };
  if (r.kind === "file" && text(r.projectId)) {
    return { kind: "file", id: r.id, projectId: r.projectId };
  }
  return null;
}

export function loadRecent(storage: Storage = localStorage): RecentEntry[] {
  let raw: unknown;
  try {
    raw = JSON.parse(storage.getItem(RECENT_KEY) ?? "[]");
  } catch {
    return [];
  }
  if (!Array.isArray(raw)) return [];
  return raw.map(entry).filter((e): e is RecentEntry => e !== null).slice(0, RECENT_MAX);
}

/** Puts `opened` first, drops its older copy and the entries `keep` rejects, and saves. */
export function recordRecent(
  opened: RecentEntry,
  keep: (e: RecentEntry) => boolean = () => true,
  storage: Storage = localStorage,
): RecentEntry[] {
  const rest = loadRecent(storage).filter((e) => !sameEntry(e, opened) && keep(e));
  const list = [opened, ...rest].slice(0, RECENT_MAX);
  try {
    storage.setItem(RECENT_KEY, JSON.stringify(list));
  } catch {
    // Storage full or blocked: the list is only not remembered.
  }
  return list;
}

/** The path of the file opened last in `projectId`, if any. */
export function lastFileOf(recent: RecentEntry[], projectId: string): string | null {
  const last = recent.find((e) => e.kind === "file" && e.projectId === projectId);
  return last ? last.id : null;
}
