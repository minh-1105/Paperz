/** Which heading of a pair's original goes with a heading of its translation, and where that
 *  heading is in the original's bookmarks. The two PDFs differ in pages, so headings are what
 *  links them. */
import type { OutlineItem } from "./outline";
import type { PdfOutlineItem } from "./pdfjs";

/** A title as compared, a heading's in TeX or a bookmark's as hyperref wrote it: TeX
 *  commands and braces removed (`\texorpdfstring` read as its bookmark text), math kept as
 *  its plain letters only (no commands, `^`, `_`), as are Greek letters and math signs, all
 *  dashes (`--`, `---`, `–`, `—`) one `-`, whitespace collapsed, lower case. */
export function normalTitle(s: string): string {
  return withoutMath(bookmarkText(s))
    .replace(/\\\\|~/g, " ")
    .replace(/\\[a-zA-Z]+\*?/g, "")
    .replace(/\\(.)/g, "$1")
    .replace(/[{}]/g, "")
    .replace(/[\u0370-\u03ff\u2200-\u22ff]/g, "")
    .replace(/-{2,3}|[\u2013\u2014]/g, "-")
    .replace(/\s+/g, " ")
    .trim()
    .toLowerCase();
}

/** `s` with each `$…$` replaced by its letters as hyperref keeps them: without commands, so
 *  `$\mu$P` leaves `P`, and without `^` and `_`. An escaped `\$` is no math. */
function withoutMath(s: string): string {
  return s.replace(/(?<!\\)\$((?:[^$\\]|\\.)*)(?<!\\)\$/g, (_, math: string) =>
    math.replace(/\\[a-zA-Z]+\s*/g, "").replace(/[\^_{}]/g, ""),
  );
}

/** `title` (a normal one) without the number hyperref may put first: `2.1 `, `II `. */
function withoutNumber(title: string): string {
  return title.replace(
    /^(?:\d+(?:\.\d+)*|(?=[mdclxvi])m{0,3}(?:cm|cd|d?c{0,3})(?:xc|xl|l?x{0,3})(?:ix|iv|v?i{0,3}))\.?\s+/,
    "",
  );
}

/** `s` with each `\texorpdfstring{A}{B}` replaced by B, what hyperref puts in the bookmark. */
function bookmarkText(s: string): string {
  const command = "\\texorpdfstring";
  const at = s.indexOf(command);
  if (at === -1) return s;
  const first = group(s, at + command.length);
  const second = first && group(s, first.end);
  if (!second) return s;
  return s.slice(0, at) + bookmarkText(second.text) + bookmarkText(s.slice(second.end));
}

/** The braced group that starts at `from` (after spaces), and where it ends. */
function group(s: string, from: number): { text: string; end: number } | null {
  const open = s.length - s.slice(from).trimStart().length;
  if (s[open] !== "{") return null;
  let depth = 0;
  for (let i = open; i < s.length; i++) {
    if (s[i] === "\\") i++;
    else if (s[i] === "{") depth++;
    else if (s[i] === "}" && --depth === 0) return { text: s.slice(open + 1, i), end: i + 1 };
  }
  return null;
}

/** For each heading of the translation, the index of its heading in the original, or `null`.
 *  Headings with the same `\label` go together; the rest are matched in order within their
 *  level, between the matched headings around them. Levels are taken from the top, so
 *  subsections stay inside their sections. */
export function matchSections(translation: OutlineItem[], original: OutlineItem[]): (number | null)[] {
  const matches: (number | null)[] = translation.map(() => null);
  const used = new Set<number>();
  const match = (index: number, to: number) => {
    if (to === -1) return;
    matches[index] = to;
    used.add(to);
  };
  translation.forEach((item, index) => {
    if (item.label === null) return;
    match(index, original.findIndex((o, i) => !used.has(i) && o.label === item.label));
  });
  const levels = [...new Set(translation.map((item) => item.level))].sort((a, b) => a - b);
  for (const level of levels) {
    translation.forEach((item, index) => {
      if (item.level !== level || matches[index] !== null) return;
      const after = matches.slice(0, index).reverse().find((m) => m !== null) ?? -1;
      const before = matches.slice(index + 1).find((m) => m !== null) ?? original.length;
      match(
        index,
        original.findIndex((o, i) => i > after && i < before && !used.has(i) && o.level === level),
      );
    });
  }
  return matches;
}

/** A heading as looked for in bookmarks: its title, and how many of that title come before. */
export function headingKey(items: OutlineItem[], index: number): { title: string; nth: number } {
  const title = normalTitle(items[index]?.title ?? "");
  const nth = items.slice(0, index).filter((item) => normalTitle(item.title) === title).length;
  return { title, nth };
}

/** The `nth` (from 0) bookmark in reading order with this title; when none has it, with
 *  this title after a number (a numbered part's `II Deep Learning`). */
export function nthBookmark(outline: PdfOutlineItem[], title: string, nth: number): PdfOutlineItem | null {
  return nthIn(titled(outline), title, nth);
}

/** The first of `keys` that has a bookmark, as [`nthBookmark`] finds it. */
export function firstBookmark(
  outline: PdfOutlineItem[],
  keys: { title: string; nth: number }[],
): PdfOutlineItem | null {
  const marks = titled(outline);
  for (const key of keys) {
    const item = nthIn(marks, key.title, key.nth);
    if (item) return item;
  }
  return null;
}

/** The [`headingKey`]s of the headings before `items[index]`, the nearest first: where to go
 *  for a heading with no bookmark of its own (starred, or a `\paragraph`). */
export function earlierKeys(items: OutlineItem[], index: number): { title: string; nth: number }[] {
  const seen = new Map<string, number>();
  return items
    .slice(0, Math.max(0, index))
    .map((item) => {
      const title = normalTitle(item.title);
      const nth = seen.get(title) ?? 0;
      seen.set(title, nth + 1);
      return { title, nth };
    })
    .reverse();
}

interface Titled {
  item: PdfOutlineItem;
  title: string;
}

/** Every bookmark in reading order, with its normal title. */
function titled(outline: PdfOutlineItem[]): Titled[] {
  const flat = (items: PdfOutlineItem[]): PdfOutlineItem[] =>
    items.flatMap((item) => [item, ...flat(item.items)]);
  return flat(outline).map((item) => ({ item, title: normalTitle(item.title) }));
}

function nthIn(marks: Titled[], title: string, nth: number): PdfOutlineItem | null {
  const wanted = normalTitle(title);
  const same = marks.filter((b) => b.title === wanted);
  const found = same.length > 0 ? same : marks.filter((b) => withoutNumber(b.title) === wanted);
  return found[nth]?.item ?? null;
}

/** The bookmark of `originalItems[index]`. */
export function findBookmark(
  outline: PdfOutlineItem[],
  originalItems: OutlineItem[],
  index: number,
): PdfOutlineItem | null {
  const { title, nth } = headingKey(originalItems, index);
  return nthBookmark(outline, title, nth);
}
