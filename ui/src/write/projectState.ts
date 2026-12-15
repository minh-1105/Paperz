/** Which project is open in write mode, its open file and its expanded folders (spec §5.1:
 *  "open folders" are kept). One `localStorage` key; a bad value falls back field by field. */

export interface ProjectState {
  projectId: string | null;
  /** The file open in the editor, relative to the project folder. */
  file: string | null;
  /** Expanded folders of the Files panel. */
  open: string[];
}

export const PROJECT_KEY = "paperz.project";

export const NO_PROJECT: ProjectState = { projectId: null, file: null, open: [] };

const str = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);

export function loadProjectState(storage: Storage = localStorage): ProjectState {
  let raw: unknown;
  try {
    raw = JSON.parse(storage.getItem(PROJECT_KEY) ?? "null");
  } catch {
    return { ...NO_PROJECT };
  }
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return { ...NO_PROJECT };
  const v = raw as Record<string, unknown>;
  const projectId = str(v.projectId);
  return {
    projectId,
    file: projectId ? str(v.file) : null,
    open:
      projectId && Array.isArray(v.open)
        ? v.open.filter((d): d is string => typeof d === "string")
        : [],
  };
}

export function saveProjectState(state: ProjectState, storage: Storage = localStorage): void {
  try {
    storage.setItem(PROJECT_KEY, JSON.stringify(state));
  } catch {
    // Storage full or blocked: the open project is only not remembered.
  }
}

/** Expands `dir` if closed, closes it if open. */
export function toggleDir(state: ProjectState, dir: string): ProjectState {
  const open = state.open.includes(dir)
    ? state.open.filter((d) => d !== dir)
    : [...state.open, dir];
  return { ...state, open };
}

/** The folders holding `path`, outermost first: `a/b/c.tex` → `a`, `a/b`. */
export function parentDirs(path: string): string[] {
  const parts = path.split("/");
  return parts.slice(0, -1).map((_, i) => parts.slice(0, i + 1).join("/"));
}
