/** Which heading of a pair's original goes with a heading of its translation, and where that
 *  heading is in the original's bookmarks. The two PDFs differ in pages, so headings are what
 *  links them. */
import type { OutlineItem } from "./outline";
import type { PdfOutlineItem } from "./pdfjs";

/** A title as compared: TeX commands and braces removed, whitespace collapsed, lower case. */
export function normalTitle(s: string): string {
  return s
    .replace(/\\\\|~/g, " ")
    .replace(/\\[a-zA-Z]+\*?/g, "")
    .replace(/\\(.)/g, "$1")
    .replace(/[{}]/g, "")
    .replace(/\s+/g, " ")
    .trim()
    .toLowerCase();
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
  const levels = [...new Set(translation.map((item) => item.level))].sort();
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

/** The `nth` (from 0) bookmark in reading order with this title. */
export function nthBookmark(outline: PdfOutlineItem[], title: string, nth: number): PdfOutlineItem | null {
  const flat = (items: PdfOutlineItem[]): PdfOutlineItem[] =>
    items.flatMap((item) => [item, ...flat(item.items)]);
  const wanted = normalTitle(title);
  return flat(outline).filter((item) => normalTitle(item.title) === wanted)[nth] ?? null;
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
