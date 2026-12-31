/** LaTeX in CodeMirror: a colour per kind of token, from the theme's `--code-*` tokens
 *  (commands, arguments, math delimiters and letters, numbers, brackets), comments italic,
 *  errors with a wavy underline, math on its own ground; `\begin…\end` folds. */
import { RangeSetBuilder, type EditorState, type Extension } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import {
  HighlightStyle,
  StreamLanguage,
  foldService,
  syntaxHighlighting,
  type StreamParser,
  type StringStream,
} from "@codemirror/language";
import { stex } from "@codemirror/legacy-modes/mode/stex";
import { tags } from "@lezer/highlight";

/** The highlight style; every colour is a token of `styles.css`, set per theme. */
export const latexHighlight = HighlightStyle.define([
  { tag: tags.tagName, color: "var(--code-command)" },
  { tag: tags.atom, color: "var(--code-argument)" },
  { tag: tags.keyword, color: "var(--code-math-delim)" },
  { tag: tags.special(tags.variableName), color: "var(--code-math)" },
  { tag: tags.number, color: "var(--code-number)" },
  { tag: tags.bracket, color: "var(--code-bracket)" },
  { tag: tags.comment, color: "var(--editor-comment)", fontStyle: "italic" },
  { tag: tags.invalid, color: "var(--code-error)", textDecoration: "underline wavy" },
]);

const MATH_ENVS = "equation|align|gather|multline|flalign|alignat|eqnarray|displaymath|math";
const MATH_BEGIN = new RegExp(`^\\\\begin\\{(${MATH_ENVS})(\\*?)\\}`);

interface LatexState {
  /** stex's own state, for the text outside math. */
  inner: unknown;
  /** What closes the math being read (`$`, `$$`, `\]`, `\)`, `\end{name}`), or null. */
  close: string | null;
  /** A math environment's `\begin{name}` is being read; its math starts at column `end`. */
  opening: { name: string; end: number } | null;
  /** In math, after `\begin` / `\end`: 1 before its `{`, 2 inside it. */
  envName: 0 | 1 | 2;
}

/** A token of math. stex's own math mode marks every character it does not list (a full stop,
 *  `\\`, `\|`, a Vietnamese letter) as an error, and does not enter math inside `equation`. */
function mathToken(stream: StringStream, state: LatexState): string | null {
  if (stream.eatSpace()) return null;
  if (state.envName === 1) {
    if (stream.eat("{")) {
      state.envName = 2;
      return "bracket";
    }
    state.envName = 0;
  }
  if (state.envName === 2) {
    if (stream.match(/^[A-Za-z*]+/)) return "atom";
    state.envName = 0;
    if (stream.eat("}")) return "bracket";
  }
  if (stream.match(/^\\(?:begin|end)(?=\{)/)) {
    state.envName = 1;
    return "tag";
  }
  if (stream.match(/^\\[A-Za-z@]+/) || stream.match(/^\\./) || stream.match(/^[\^_&]/)) return "tag";
  if (stream.match(/^\p{L}+/u)) return "variableName.special";
  if (stream.match(/^(\d+\.\d*|\d*\.\d+|\d+)/)) return "number";
  const ch = stream.next();
  if (ch === "%") {
    stream.skipToEnd();
    return "comment";
  }
  return ch !== undefined && "{}[]()".includes(ch) ? "bracket" : null;
}

const MATH_OPENERS: [string, string][] = [
  ["$$", "$$"],
  ["$", "$"],
  ["\\[", "\\]"],
  ["\\(", "\\)"],
];

/** stex for the text, own tokens for math: `$…$`, `\[…\]`, `\(…\)` and math environments. */
const latexParser: StreamParser<LatexState> = {
  ...(stex as StreamParser<unknown>),
  name: "latex",
  startState: (unit) => ({ inner: stex.startState?.(unit), close: null, opening: null, envName: 0 }),
  copyState: (state) => ({
    inner: stex.copyState ? stex.copyState(state.inner) : state.inner,
    close: state.close,
    opening: state.opening && { ...state.opening },
    envName: state.envName,
  }),
  blankLine: (state, unit) => {
    // Math never runs across a blank line.
    state.close = null;
    state.opening = null;
    state.envName = 0;
    stex.blankLine?.(state.inner, unit);
  },
  token(stream, state) {
    const { close } = state;
    if (close !== null) {
      if (close.startsWith("\\end{")) {
        if (!stream.match(close, false)) return mathToken(stream, state);
        state.close = null;
        return stex.token(stream, state.inner);
      }
      if (stream.match(close)) {
        state.close = null;
        return "keyword";
      }
      return mathToken(stream, state);
    }
    for (const [open, end] of MATH_OPENERS) {
      if (stream.match(open)) {
        state.close = end;
        return "keyword";
      }
    }
    const begin = stream.match(MATH_BEGIN, false);
    if (begin && typeof begin === "object") {
      state.opening = { name: `${begin[1] ?? ""}${begin[2] ?? ""}`, end: stream.pos + begin[0].length };
    }
    const style = stex.token(stream, state.inner);
    if (state.opening && stream.pos >= state.opening.end) {
      state.close = `\\end{${state.opening.name}}`;
      state.opening = null;
    }
    return style;
  },
};

const latex = StreamLanguage.define(latexParser);

const MATH = new RegExp(
  [
    "\\$\\$[\\s\\S]*?\\$\\$",
    "\\\\\\[[\\s\\S]*?\\\\\\]",
    "\\\\\\([\\s\\S]*?\\\\\\)",
    `\\\\begin\\{(${MATH_ENVS})\\*?\\}[\\s\\S]*?\\\\end\\{\\1\\*?\\}`,
    // An escaped character (`\$`, or `\\` before a `[2pt]`): stepped over whole, so it opens nothing.
    "(?<escaped>\\\\[\\s\\S])",
    "\\$(?:[^$\\\\\\n]|\\\\.)+\\$",
  ].join("|"),
  "g",
);

/** The math of `text` as `[from, to)` offsets: `$…$`, `$$…$$`, `\[…\]`, `\(…\)` and display
 *  environments. Comments are skipped, and an escaped character (`\$`, `\\[2pt]`) opens nothing. */
export function mathRanges(text: string): [number, number][] {
  const ranges: [number, number][] = [];
  const masked = maskComments(text);
  for (const match of masked.matchAll(MATH)) {
    if (match.groups?.escaped) continue;
    const from = match.index ?? 0;
    ranges.push([from, from + match[0].length]);
  }
  return ranges;
}

/** `text` with each comment's characters replaced by spaces (offsets kept). */
export function maskComments(text: string): string {
  return text.replace(/(^|[^\\])(%[^\n]*)/g, (_, before: string, comment: string) =>
    before + " ".repeat(comment.length),
  );
}

const mathMark = Decoration.mark({ class: "cm-math" });

function mathDecorations(state: EditorState): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  for (const [from, to] of mathRanges(state.doc.toString())) builder.add(from, to, mathMark);
  return builder.finish();
}

const mathGround = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = mathDecorations(view.state);
    }
    update(update: ViewUpdate) {
      if (update.docChanged) this.decorations = mathDecorations(update.state);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

const BEGIN = /\\begin\{([^}]+)\}/;

/** Folds a `\begin{x}` line down to the line before its `\end{x}` (nested ones counted). */
export const environmentFolding = foldService.of((state, lineStart, lineEnd) => {
  const line = state.doc.lineAt(lineStart);
  const match = BEGIN.exec(state.sliceDoc(lineStart, lineEnd));
  if (!match) return null;
  const name = match[1] ?? "";
  const begin = `\\begin{${name}}`;
  const end = `\\end{${name}}`;
  let depth = 0;
  for (let n = line.number; n <= state.doc.lines; n++) {
    const text = state.doc.line(n).text;
    const from = n === line.number ? (match.index ?? 0) : 0;
    for (let i = from; i < text.length; i++) {
      if (text.startsWith(begin, i)) depth++;
      else if (text.startsWith(end, i) && --depth === 0) {
        if (n <= line.number + 1) return null;
        return { from: line.to, to: state.doc.line(n - 1).to };
      }
    }
  }
  return null;
});

/** Everything LaTeX-specific the editor needs. */
export function latexSupport(): Extension {
  return [latex, syntaxHighlighting(latexHighlight), mathGround, environmentFolding];
}
