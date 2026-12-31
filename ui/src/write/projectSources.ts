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
  /** Paths of the project's other `.tex` files. */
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
  const files = useMemo(() => filesToRead(tree, path), [tree, path]);
  // What the reads depend on: a file paired as an original (read-only) after the fact counts.
  const sizes = useMemo(
    () => tree.map((e) => `${e.kind}:${e.read_only ? "ro" : "rw"}:${e.path}:${e.size}`).join("|"),
    [tree],
  );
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
  // While another read runs, the last one of this project stays (the file just opened is
  // taken out of it, the file just left is missing until the read lands).
  const sameProject = read.key.split("\n", 1)[0] === projectId;
  const texts = read.key === key || sameProject ? read.texts.filter((t) => t.path !== path) : [];
  // One object while nothing changes, so the editor sees the same sources.
  return useMemo(() => {
    const entries = tree.filter((e) => e.kind === "file" && !e.read_only);
    // A PDF beside a .tex of the same name is what compiling it gave, not a picture.
    const compiled = new Set(
      entries.filter((e) => extension(e.path) === ".tex").map((e) => `${e.path.slice(0, -".tex".length)}.pdf`),
    );
    return {
      texts,
      images: entries
        .filter((e) => IMAGE_EXTENSIONS.includes(extension(e.path)) && !compiled.has(e.path))
        .map((e) => e.path),
      texFiles: entries.filter((e) => extension(e.path) === ".tex" && e.path !== path).map((e) => e.path),
    };
    // `sizes` and `path` stand for the tree and the open file; `read` for the texts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [read, sizes, path, sameProject]);
}
