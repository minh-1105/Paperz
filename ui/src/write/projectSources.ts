/** What the editor's suggestions know about the rest of the project: the text of its `.tex`
 *  and `.bib` files, its images and its `.tex` paths. Read when the open file or the tree
 *  changes, never on a keystroke. */
import { useEffect, useMemo, useState } from "react";
import { readProjectFile } from "../api/commands";
import type { FileEntry } from "../api/generated";
import { maskComments } from "./latexLanguage";

export interface ProjectSources {
  /** Project `.tex` and `.bib` files other than the open one, as last read. */
  texts: { path: string; text: string }[];
  /** Paths of the project's images, from the project folder. */
  images: string[];
  /** Paths of every project `.tex` file, the open one included. */
  texFiles: string[];
}

export const NO_SOURCES: ProjectSources = { texts: [], images: [], texFiles: [] };

export const IMAGE_EXTENSIONS = [".png", ".jpg", ".jpeg", ".pdf", ".eps", ".svg"];

/** Files larger than this are not read for suggestions. */
const MAX_BYTES = 1024 * 1024;
/** At most this many files are read. */
const MAX_FILES = 200;

const LABEL = /\\label\s*\{\s*([^{}\s]+)\s*\}/g;

/** The names of the `\label{…}`s in `text`, in order; labels in comments are skipped. */
export function labelsIn(text: string): string[] {
  return [...maskComments(text).matchAll(LABEL)].map((m) => m[1] ?? "").filter(Boolean);
}

const ENTRY = /@\s*([A-Za-z]+)\s*[{(]\s*([^,\s{}()]+)\s*,/g;
const SKIPPED = new Set(["comment", "string", "preamble"]);

/** The value of a `{…}` (nested braces kept) or `"…"` field starting at `at`; null if neither. */
function fieldValue(text: string, at: number): string | null {
  const open = text[at];
  if (open === '"') {
    const end = text.indexOf('"', at + 1);
    return end === -1 ? null : text.slice(at + 1, end);
  }
  if (open !== "{") return null;
  let depth = 0;
  for (let i = at; i < text.length; i++) {
    if (text[i] === "\\") i++;
    else if (text[i] === "{") depth++;
    else if (text[i] === "}" && --depth === 0) return text.slice(at + 1, i);
  }
  return null;
}

/** The entries of a `.bib` text, each with its title (braces dropped, spaces collapsed; "" when
 *  it has none). `@comment`, `@string` and `@preamble` are not entries. */
export function bibEntries(text: string): { key: string; title: string }[] {
  const found: { key: string; title: string }[] = [];
  const starts = [...text.matchAll(ENTRY)];
  starts.forEach((m, i) => {
    const kind = (m[1] ?? "").toLowerCase();
    const key = m[2];
    if (!key || SKIPPED.has(kind)) return;
    const from = (m.index ?? 0) + m[0].length;
    const body = text.slice(from, starts[i + 1]?.index ?? text.length);
    const field = /(?:^|[\s,])title\s*=\s*/i.exec(body);
    const raw = field ? fieldValue(body, field.index + field[0].length) : null;
    const title = (raw ?? "").replace(/[{}]/g, "").replace(/\s+/g, " ").trim();
    found.push({ key, title });
  });
  return found;
}

const extension = (path: string) => {
  const dot = path.lastIndexOf(".");
  return dot === -1 ? "" : path.slice(dot).toLowerCase();
};

/** The project files the suggestions read: `.tex` and `.bib`, not the original's, not too large,
 *  not the open one. */
function filesToRead(tree: FileEntry[], open: string | null): string[] {
  return tree
    .filter(
      (e) =>
        e.kind === "file" &&
        !e.read_only &&
        e.size <= MAX_BYTES &&
        e.path !== open &&
        (extension(e.path) === ".tex" || extension(e.path) === ".bib"),
    )
    .slice(0, MAX_FILES)
    .map((e) => e.path);
}

/** The sources of the project around the open file `path`, read from `tree`. */
export function useProjectSources(projectId: string, tree: FileEntry[], path: string | null): ProjectSources {
  const files = filesToRead(tree, path);
  const sizes = tree.map((e) => `${e.path}:${e.size}`).join("|");
  const key = `${projectId}\n${path ?? ""}\n${sizes}`;
  const [read, setRead] = useState<{ key: string; texts: ProjectSources["texts"] }>({ key: "", texts: [] });
  useEffect(() => {
    let live = true;
    void Promise.all(
      files.map((file) =>
        readProjectFile(projectId, file).then(
          (text) => ({ path: file, text }),
          () => null,
        ),
      ),
    ).then((texts) => {
      if (live) setRead({ key, texts: texts.filter((t): t is { path: string; text: string } => t !== null) });
    });
    return () => {
      live = false;
    };
    // `key` stands for the project, the open file and the files' paths and sizes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  const ready = read.key === key;
  // One object while nothing changes, so the editor sees the same sources.
  return useMemo(() => {
    const entries = tree.filter((e) => e.kind === "file");
    return {
      texts: ready ? read.texts : [],
      images: entries.filter((e) => IMAGE_EXTENSIONS.includes(extension(e.path))).map((e) => e.path),
      texFiles: entries.filter((e) => extension(e.path) === ".tex").map((e) => e.path),
    };
    // `sizes` stands for the tree.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready, read, sizes]);
}
