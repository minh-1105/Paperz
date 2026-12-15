// "Trực quan": a read-only reading of a .tex file, block by block (spec §5.3). Not a TeX
// engine: headings, paragraphs with simple styling, math (KaTeX), code, and every other
// command or environment shown small, each block knowing its first line.

export type Inline =
  | { kind: "text"; text: string; style?: "bold" | "italic" | "code" }
  | { kind: "math"; latex: string }
  /** A command not read here, shown small as written. */
  | { kind: "command"; text: string };

export type VisualBlock =
  | { kind: "title"; text: Inline[]; line: number }
  | { kind: "heading"; level: 1 | 2 | 3 | 4; text: Inline[]; line: number }
  | { kind: "paragraph"; text: Inline[]; line: number }
  | { kind: "math"; latex: string; line: number }
  | { kind: "code"; text: string; line: number }
  /** `\begin{figure}`, `\maketitle`, `\includegraphics{…}`: shown small. */
  | { kind: "command"; text: string; line: number };

const HEADINGS: Record<string, 1 | 2 | 3 | 4> = {
  chapter: 1,
  section: 1,
  subsection: 2,
  subsubsection: 3,
  paragraph: 4,
};
const MATH_ENVS = new Set([
  "equation",
  "align",
  "gather",
  "multline",
  "flalign",
  "eqnarray",
  "displaymath",
  "math",
]);
const CODE_ENVS = new Set(["verbatim", "lstlisting", "minted", "Verbatim"]);
const STYLES: Record<string, "bold" | "italic" | "code"> = {
  textbf: "bold",
  emph: "italic",
  textit: "italic",
  texttt: "code",
};
const ESCAPED = new Set(["%", "&", "_", "#", "$", "{", "}"]);

/** `line` without its comment (from the first `%` not escaped). */
export function stripComment(line: string): string {
  for (let i = 0; i < line.length; i++) {
    if (line[i] === "\\") {
      i++;
    } else if (line[i] === "%") {
      return line.slice(0, i);
    }
  }
  return line;
}

/** The content of the `{…}` group starting at `open` (a `{`), and the index after it. */
function group(s: string, open: number): { text: string; end: number } | null {
  if (s[open] !== "{") return null;
  let depth = 0;
  for (let i = open; i < s.length; i++) {
    const c = s[i];
    if (c === "\\") {
      i++;
    } else if (c === "{") {
      depth++;
    } else if (c === "}") {
      depth--;
      if (depth === 0) return { text: s.slice(open + 1, i), end: i + 1 };
    }
  }
  return null;
}

/** A command name at `i` (after its `\`), with a trailing `*`. */
function commandName(s: string, i: number): string {
  const m = /^[a-zA-Z@]+\*?/.exec(s.slice(i));
  return m ? m[0] : "";
}

/** Index after `[…]` options and `{…}` groups starting at `i`. */
function skipArgs(s: string, i: number): number {
  let at = i;
  for (;;) {
    while (s[at] === " ") at++;
    if (s[at] === "[") {
      const close = s.indexOf("]", at);
      if (close < 0) return at;
      at = close + 1;
    } else if (s[at] === "{") {
      const g = group(s, at);
      if (!g) return at;
      at = g.end;
    } else {
      return at;
    }
  }
}

/** The inline pieces of paragraph text. */
export function inline(text: string): Inline[] {
  const out: Inline[] = [];
  let buf = "";
  const flush = () => {
    if (buf) out.push({ kind: "text", text: buf });
    buf = "";
  };
  let i = 0;
  while (i < text.length) {
    const c = text[i] ?? "";
    if (c === "$") {
      const end = text.indexOf("$", i + 1);
      if (end > i) {
        flush();
        out.push({ kind: "math", latex: text.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }
    if (c === "\\") {
      const next = text[i + 1] ?? "";
      if (ESCAPED.has(next)) {
        buf += next;
        i += 2;
        continue;
      }
      if (next === "(") {
        const end = text.indexOf("\\)", i + 2);
        if (end > 0) {
          flush();
          out.push({ kind: "math", latex: text.slice(i + 2, end) });
          i = end + 2;
          continue;
        }
      }
      if (next === "\\") {
        buf += " ";
        i += 2;
        continue;
      }
      const name = commandName(text, i + 1);
      if (name) {
        const after = i + 1 + name.length;
        const style = STYLES[name];
        const g = style ? group(text, after) : null;
        flush();
        if (style && g) {
          out.push({ kind: "text", text: plain(g.text), style });
          i = g.end;
        } else {
          const end = skipArgs(text, after);
          out.push({ kind: "command", text: text.slice(i, end).trim() });
          i = end;
        }
        continue;
      }
    }
    if (c === "~") {
      buf += "\u00a0";
    } else if (c === "{" || c === "}") {
      // Grouping only.
    } else if (text.startsWith("---", i)) {
      buf += "—";
      i += 3;
      continue;
    } else if (text.startsWith("--", i)) {
      buf += "–";
      i += 2;
      continue;
    } else if (text.startsWith("``", i)) {
      buf += "“";
      i += 2;
      continue;
    } else if (text.startsWith("''", i)) {
      buf += "”";
      i += 2;
      continue;
    } else {
      buf += c;
    }
    i++;
  }
  flush();
  return out;
}

/** Text with its escapes read and other commands dropped (inside bold, italics…). */
function plain(text: string): string {
  return inline(text)
    .map((p) => (p.kind === "text" ? p.text : p.kind === "math" ? `$${p.latex}$` : ""))
    .join("");
}

/** The blocks of a .tex file. With `\begin{document}`, only the body is read (plus the
 *  title from the preamble). Lines count from 1. */
export function visualBlocks(source: string): VisualBlock[] {
  const lines = source.split("\n").map((l) => l.replace(/\r$/, ""));
  const blocks: VisualBlock[] = [];
  let start = 0;
  let stop = lines.length;
  const begin = lines.findIndex((l) => /\\begin\{document\}/.test(stripComment(l)));
  if (begin >= 0) {
    const preamble = lines.slice(0, begin).map(stripComment).join("\n");
    const at = preamble.search(/\\title\s*\{/);
    if (at >= 0) {
      const g = group(preamble, preamble.indexOf("{", at));
      if (g) {
        const line = preamble.slice(0, at).split("\n").length;
        blocks.push({ kind: "title", text: inline(g.text), line });
      }
    }
    start = begin + 1;
    const end = lines.findIndex((l, i) => i > begin && /\\end\{document\}/.test(stripComment(l)));
    if (end > 0) stop = end;
  }

  let para: { lines: string[]; line: number } | null = null;
  const flush = () => {
    if (para) {
      const text = para.lines.join(" ").replace(/\s+/g, " ").trim();
      if (text) blocks.push({ kind: "paragraph", text: inline(text), line: para.line });
    }
    para = null;
  };
  /** Lines from `from` up to the one matching `end`; returns the index after it. */
  const collect = (from: number, end: RegExp, first: string): { body: string; next: number } => {
    const body: string[] = [first];
    let i = from;
    while (i < stop) {
      const raw = lines[i] ?? "";
      const m = end.exec(raw);
      if (m) {
        body.push(raw.slice(0, m.index));
        return { body: body.join("\n"), next: i + 1 };
      }
      body.push(raw);
      i++;
    }
    return { body: body.join("\n"), next: i };
  };

  let i = start;
  while (i < stop) {
    const line = i + 1;
    const raw = lines[i] ?? "";
    const text = stripComment(raw).trim();
    if (text === "") {
      flush();
      i++;
      continue;
    }
    const env = /^\\begin\{([^}]+)\}/.exec(text);
    if (env) {
      const name = env[1] ?? "";
      const base = name.replace(/\*$/, "");
      const rest = text.slice(env[0].length);
      if (CODE_ENVS.has(base)) {
        flush();
        const endRe = new RegExp(`\\\\end\\{${name.replace("*", "\\*")}\\}`);
        const { body, next } = collect(i + 1, endRe, "");
        blocks.push({ kind: "code", text: body.replace(/^\n/, "").replace(/\n$/, ""), line });
        i = next;
        continue;
      }
      if (MATH_ENVS.has(base)) {
        flush();
        const endRe = new RegExp(`\\\\end\\{${name.replace("*", "\\*")}\\}`);
        const sameLine = endRe.exec(rest);
        if (sameLine) {
          blocks.push({ kind: "math", latex: mathOf(base, name, rest.slice(0, sameLine.index)), line });
          i++;
          continue;
        }
        const { body, next } = collect(i + 1, endRe, rest);
        blocks.push({ kind: "math", latex: mathOf(base, name, body), line });
        i = next;
        continue;
      }
    }
    if (text.startsWith("\\[") || text.startsWith("$$")) {
      flush();
      const close = text.startsWith("\\[") ? "\\]" : "$$";
      const rest = text.slice(2);
      const at = rest.indexOf(close);
      if (at >= 0) {
        blocks.push({ kind: "math", latex: rest.slice(0, at).trim(), line });
        i++;
        continue;
      }
      const endRe = close === "\\]" ? /\\\]/ : /\$\$/;
      const { body, next } = collect(i + 1, endRe, rest);
      blocks.push({ kind: "math", latex: body.trim(), line });
      i = next;
      continue;
    }
    const heading = /^\\([a-z]+)\*?\s*(?:\[[^\]]*\])?\s*\{/.exec(text);
    const level = heading ? HEADINGS[heading[1] ?? ""] : undefined;
    if (heading && level) {
      flush();
      const g = group(text, heading[0].length - 1);
      blocks.push({ kind: "heading", level, text: inline(g ? g.text : text.slice(heading[0].length)), line });
      i++;
      continue;
    }
    if (isCommandLine(text)) {
      flush();
      blocks.push({ kind: "command", text, line });
      i++;
      continue;
    }
    if (!para) para = { lines: [], line };
    para.lines.push(text);
    i++;
  }
  flush();
  return blocks;
}

/** KaTeX reads `align` and its kind as `aligned` inside display math. */
function mathOf(base: string, name: string, body: string): string {
  if (base === "equation" || base === "displaymath" || base === "math") return body.trim();
  if (base === "align" || base === "flalign" || base === "eqnarray") {
    return `\\begin{aligned}${body}\\end{aligned}`;
  }
  if (base === "gather") return `\\begin{gathered}${body}\\end{gathered}`;
  return `\\begin{${name}}${body}\\end{${name}}`;
}

/** A line that is only commands (`\maketitle`, `\end{figure}`, `\includegraphics{…}`), not
 *  text that starts with a styling command. */
function isCommandLine(text: string): boolean {
  if (!text.startsWith("\\")) return false;
  let i = 0;
  while (i < text.length) {
    while (text[i] === " ") i++;
    if (i >= text.length) return true;
    if (text[i] !== "\\") return false;
    const name = commandName(text, i + 1);
    if (!name || STYLES[name] || ESCAPED.has(text[i + 1] ?? "")) return false;
    i = skipArgs(text, i + 1 + name.length);
  }
  return true;
}
