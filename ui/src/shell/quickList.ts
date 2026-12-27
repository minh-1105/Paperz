/** The rows of quick open: what can be opened, and how a query orders it. */
import type { FileEntry, PaperSummary, ProjectMeta, SectionSummary } from "../api/generated";
import { fuzzyMatch } from "./fuzzy";
import { sameEntry, type RecentEntry } from "./recent";

export type QuickItem =
  | { kind: "paper"; id: string; name: string; detail: string }
  /** `pair`: an original with its translation. */
  | { kind: "project"; id: string; name: string; detail: string; pair?: boolean }
  /** `id` is the path in the project. */
  | { kind: "file"; id: string; projectId: string; name: string; detail: string }
  | { kind: "section"; id: string; docId: string; name: string; detail: string };

export interface QuickSources {
  papers: PaperSummary[];
  projects: ProjectMeta[];
  /** The open project's tree; only its files are listed. */
  openProject: { id: string; tree: FileEntry[] } | null;
  /** Other projects' trees, fetched to check their recent files; only those are listed. */
  otherTrees: Record<string, FileEntry[]>;
  openPaper: { docId: string; title: string; sections: SectionSummary[] } | null;
  recent: RecentEntry[];
}

export interface Ranked {
  item: QuickItem;
  /** Indices into `item.name` of the letters that matched. */
  marks: number[];
}

const AUTHORS_SHOWN = 3;
/** Added to a recent item's score: less than one tier of `fuzzyMatch`, so it only breaks
 *  near ties. */
const RECENT_BOOST = 500;
const KIND_ORDER: Record<QuickItem["kind"], number> = { paper: 0, project: 1, file: 2, section: 3 };

function fileItem(projectId: string, path: string): QuickItem {
  const cut = path.lastIndexOf("/");
  return {
    kind: "file",
    id: path,
    projectId,
    name: path.slice(cut + 1),
    detail: cut === -1 ? "" : path.slice(0, cut),
  };
}

/** Names and details are composed (NFC), so match indices are those of the text shown. */
export function buildItems(s: QuickSources): QuickItem[] {
  return collect(s).map((item) => ({
    ...item,
    name: item.name.normalize("NFC"),
    detail: item.detail.normalize("NFC"),
  }));
}

function collect(s: QuickSources): QuickItem[] {
  const titles = new Map(s.papers.map((p) => [p.doc_id, p.title]));
  const items: QuickItem[] = s.papers.map((p) => ({
    kind: "paper",
    id: p.doc_id,
    name: p.title,
    detail: p.authors.slice(0, AUTHORS_SHOWN).join(", "),
  }));
  for (const p of s.projects) {
    const detail = (p.source_doc && titles.get(p.source_doc)) || "";
    items.push({ kind: "project", id: p.id, name: p.name, detail, pair: Boolean(p.disk_original) });
  }
  if (s.openProject) {
    const { id, tree } = s.openProject;
    for (const e of tree) if (e.kind === "file") items.push(fileItem(id, e.path));
  }
  for (const r of s.recent) {
    if (r.kind !== "file" || r.projectId === s.openProject?.id) continue;
    const tree = s.otherTrees[r.projectId];
    if (tree?.some((e) => e.kind === "file" && e.path === r.id)) {
      items.push(fileItem(r.projectId, r.id));
    }
  }
  if (s.openPaper) {
    const { docId, title, sections } = s.openPaper;
    for (const sec of sections) {
      if (sec.heading.trim() === "") continue;
      items.push({ kind: "section", id: sec.id, docId, name: sec.heading, detail: title });
    }
  }
  return items;
}

/** What opening `item` records in the recent list; sections are not recorded. */
export function entryOf(item: QuickItem): RecentEntry | null {
  switch (item.kind) {
    case "paper":
    case "project":
      return { kind: item.kind, id: item.id };
    case "file":
      return { kind: "file", id: item.id, projectId: item.projectId };
    case "section":
      return null;
  }
}

const isRecent = (item: QuickItem, recent: RecentEntry[]) => {
  const e = entryOf(item);
  return e !== null && recent.some((r) => sameEntry(r, e));
};

/** The rows for `query`. With no query: recent items (but `current`) newest first, then the
 *  open project's files and the open paper's sections. At most `cap` rows. */
export function rankItems(
  items: QuickItem[],
  query: string,
  recent: RecentEntry[],
  current: RecentEntry | null,
  cap = 50,
): Ranked[] {
  const isCurrent = (item: QuickItem) => {
    const e = entryOf(item);
    return current !== null && e !== null && sameEntry(e, current);
  };

  if (query.trim() === "") {
    const rows: QuickItem[] = [];
    const taken = new Set<QuickItem>();
    // The project of the open file comes after the other recent items: going back means
    // somewhere else.
    const openFileProject = current?.kind === "file" ? current.projectId : null;
    const later: QuickItem[] = [];
    for (const r of recent) {
      const item = items.find((i) => {
        const e = entryOf(i);
        return e !== null && sameEntry(e, r);
      });
      if (!item || isCurrent(item) || taken.has(item)) continue;
      taken.add(item);
      if (item.kind === "project" && item.id === openFileProject) later.push(item);
      else rows.push(item);
    }
    rows.push(...later);
    for (const kind of ["file", "section"] as const) {
      for (const item of items) {
        if (rows.length >= cap) break;
        if (item.kind === kind && !isCurrent(item) && !taken.has(item)) {
          taken.add(item);
          rows.push(item);
        }
      }
    }
    return rows.slice(0, cap).map((item) => ({ item, marks: [] }));
  }

  const scored: { item: QuickItem; marks: number[]; score: number; order: number }[] = [];
  items.forEach((item, order) => {
    let match = fuzzyMatch(query, item.name);
    if (!match && item.kind === "file") {
      const byPath = fuzzyMatch(query, item.id);
      if (byPath) match = { score: byPath.score, marks: [] };
    }
    if (!match) return;
    const score = match.score + (isRecent(item, recent) ? RECENT_BOOST : 0);
    scored.push({ item, marks: match.marks, score, order });
  });
  scored.sort(
    (a, b) =>
      b.score - a.score ||
      KIND_ORDER[a.item.kind] - KIND_ORDER[b.item.kind] ||
      a.order - b.order,
  );
  return scored.slice(0, cap).map(({ item, marks }) => ({ item, marks }));
}
