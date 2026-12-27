/** The headings of a LaTeX file, for the Files panel's outline. */

export interface OutlineItem {
  /** `part` 0, `chapter` 1, `section` 2, `subsection` 3, `subsubsection` 4, `paragraph` 5. */
  level: 0 | 1 | 2 | 3 | 4 | 5;
  title: string;
  /** 1-based line number. */
  line: number;
  /** The heading's `\label{…}`, when it has one. */
  label: string | null;
}

const LEVELS: Record<string, OutlineItem["level"]> = {
  part: 0,
  chapter: 1,
  section: 2,
  subsection: 3,
  subsubsection: 4,
  paragraph: 5,
};
const HEADING = /\\(part|chapter|section|subsection|subsubsection|paragraph)\*?\s*(?:\[[^\]]*\])?\s*\{/g;
const LABEL = /\\label\s*\{([^{}]*)\}/;
const LABELS = new RegExp(LABEL.source, "g");

/** The headings from `\part` to `\paragraph` (starred or with a short title too), in
 *  order; headings in comments are left out. The title is the text in braces, nested braces
 *  kept, cut at the end of the line when the braces do not close there. */
export function outline(text: string): OutlineItem[] {
  const items: OutlineItem[] = [];
  const lines = text.split(/\r?\n/).map(withoutComment);
  lines.forEach((line, index) => {
    const matches = [...line.matchAll(HEADING)];
    matches.forEach((match, i) => {
      const level = LEVELS[match[1] ?? ""];
      if (level === undefined) return;
      const start = (match.index ?? 0) + match[0].length;
      const next = matches[i + 1];
      // A label belongs to the last heading before it, so the search stops at the next one.
      const label = labelIn(line.slice(start, next?.index)) ?? (next ? null : labelBelow(lines, index));
      const text = braced(line, start);
      // A label inside the title is no part of it (and is found above as the label).
      const title = LABEL.test(text) ? text.replace(LABELS, "").replace(/\s+/g, " ") : text;
      items.push({ level, title: title.trim(), line: index + 1, label });
    });
  });
  return items;
}

/** The index of the last heading at or before `line` (1-based), or `null` above the first. */
export function currentHeading(items: OutlineItem[], line: number): number | null {
  let current: number | null = null;
  for (const [index, item] of items.entries()) {
    if (item.line > line) break;
    current = index;
  }
  return current;
}

/** The index after the last heading under `items[index]`. */
export function childrenEnd(items: OutlineItem[], index: number): number {
  const level = items[index]?.level ?? 0;
  const end = items.findIndex((item, i) => i > index && item.level <= level);
  return end === -1 ? items.length : end;
}

function labelIn(text: string): string | null {
  return LABEL.exec(text)?.[1] ?? null;
}

/** The label that starts the first line after `index` that has text. A `\label` further in
 *  belongs to what comes before it there (an equation, a figure). */
function labelBelow(lines: string[], index: number): string | null {
  let below = "";
  for (let i = index + 1; i < lines.length; i++) {
    if (lines[i]?.trim()) {
      below = lines[i] ?? "";
      break;
    }
  }
  if (!below.trimStart().startsWith("\\label")) return null;
  const [beforeHeading = ""] = below.split(new RegExp(HEADING.source), 1);
  return labelIn(beforeHeading);
}

/** `line` up to its first `%` that is not escaped as `\%`. */
function withoutComment(line: string): string {
  for (let i = 0; i < line.length; i++) {
    if (line[i] === "%" && (i === 0 || line[i - 1] !== "\\")) return line.slice(0, i);
  }
  return line;
}

/** The text from `start` to the `}` that closes the brace before it. */
function braced(line: string, start: number): string {
  let depth = 1;
  for (let i = start; i < line.length; i++) {
    if (line[i] === "\\") {
      i++;
    } else if (line[i] === "{") {
      depth++;
    } else if (line[i] === "}" && --depth === 0) {
      return line.slice(start, i);
    }
  }
  return line.slice(start);
}
