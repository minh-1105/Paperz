/** The headings of a LaTeX file, for the Files panel's outline. */

export interface OutlineItem {
  level: 1 | 2 | 3;
  title: string;
  /** 1-based line number. */
  line: number;
}

const LEVELS: Record<string, 1 | 2 | 3> = { section: 1, subsection: 2, subsubsection: 3 };
const HEADING = /\\(section|subsection|subsubsection)\*?\s*(?:\[[^\]]*\])?\s*\{/g;

/** `\section`, `\subsection` and `\subsubsection` (starred or with a short title too), in
 *  order; headings in comments are left out. The title is the text in braces, nested braces
 *  kept, cut at the end of the line when the braces do not close there. */
export function outline(text: string): OutlineItem[] {
  const items: OutlineItem[] = [];
  text.split(/\r?\n/).forEach((raw, index) => {
    const line = withoutComment(raw);
    for (const match of line.matchAll(HEADING)) {
      const level = LEVELS[match[1] ?? ""];
      if (!level) continue;
      const start = (match.index ?? 0) + match[0].length;
      items.push({ level, title: braced(line, start).trim(), line: index + 1 });
    }
  });
  return items;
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
