/** LaTeX in CodeMirror: a colour per kind of token, from the theme's `--code-*` tokens
 *  (commands, arguments, math delimiters and letters, numbers, brackets), comments italic,
 *  errors with a wavy underline, math on its own ground; `\begin…\end` folds. */
import { RangeSetBuilder, type EditorState, type Extension } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { HighlightStyle, StreamLanguage, foldService, syntaxHighlighting } from "@codemirror/language";
import { stex } from "@codemirror/legacy-modes/mode/stex";
import { tags } from "@lezer/highlight";

const latex = StreamLanguage.define(stex);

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
const MATH = new RegExp(
  [
    "\\$\\$[\\s\\S]*?\\$\\$",
    "\\\\\\[[\\s\\S]*?\\\\\\]",
    "\\\\\\([\\s\\S]*?\\\\\\)",
    `\\\\begin\\{(${MATH_ENVS})\\*?\\}[\\s\\S]*?\\\\end\\{\\1\\*?\\}`,
    "\\$(?:[^$\\\\\\n]|\\\\.)+\\$",
  ].join("|"),
  "g",
);

/** The math of `text` as `[from, to)` offsets: `$…$`, `$$…$$`, `\[…\]`, `\(…\)` and display
 *  environments. Comments are skipped, and an escaped `\$` opens nothing. */
export function mathRanges(text: string): [number, number][] {
  const ranges: [number, number][] = [];
  const masked = maskComments(text);
  for (const match of masked.matchAll(MATH)) {
    const from = match.index ?? 0;
    if (from > 0 && masked[from - 1] === "\\") continue;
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
