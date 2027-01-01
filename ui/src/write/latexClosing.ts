import { EditorState, Prec, type Extension } from "@codemirror/state";
import { EditorView, keymap, type Command } from "@codemirror/view";
import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import { getIndentUnit, indentString } from "@codemirror/language";
import { matchingEnd } from "./latexCompletion";

/** The characters that get their partner; quotes are apostrophes and TeX quotes in prose. */
const BRACKETS = ["(", "[", "{", "$"];

/** Environments whose body is not indented: the whole document, and text kept as typed. */
const FLAT = new Set(["document", "verbatim", "Verbatim", "lstlisting", "minted", "comment"]);

/** `\begin{name}` at the end of the text before the cursor, with any `[…]` / `{…}`
 *  arguments after it. */
const BEGIN_AT_END = /\\begin\{([A-Za-z]+\*?)\}(?:\[[^\]\n]*\]|\{[^{}\n]*\})*\s*$/;

/** After an odd run of backslashes, a bracket or dollar is an escape or a math delimiter
 *  (`\{`, `\$`, `\[`): it goes in alone. */
const escapedInput = EditorView.inputHandler.of((view, from, to, text) => {
  if (!BRACKETS.includes(text) || from !== to) return false;
  const before = view.state.sliceDoc(Math.max(0, from - 64), from);
  const run = /\\*$/.exec(before)?.[0].length ?? 0;
  if (run % 2 === 0) return false;
  view.dispatch({
    changes: { from, insert: text },
    selection: { anchor: from + text.length },
    userEvent: "input.type",
    scrollIntoView: true,
  });
  return true;
});

/** Enter at the end of a `\begin{name}` line that is not closed further down: an empty,
 *  indented line for the cursor, then `\end{name}` at the line's own indent. */
export const closeEnvironment: Command = (view) => {
  const { state } = view;
  const range = state.selection.main;
  if (state.selection.ranges.length !== 1 || !range.empty) return false;
  const line = state.doc.lineAt(range.head);
  const before = line.text.slice(0, range.head - line.from);
  const after = line.text.slice(range.head - line.from);
  if (after.trim() !== "") return false;
  const name = BEGIN_AT_END.exec(before)?.[1];
  if (!name) return false;
  if (matchingEnd(state.doc.toString(), range.head, name) !== null) return false;
  const indent = /^\s*/.exec(line.text)?.[0] ?? "";
  const inner = FLAT.has(name) ? indent : indent + indentString(state, getIndentUnit(state));
  const insert = `\n${inner}\n${indent}\\end{${name}}`;
  view.dispatch({
    changes: { from: range.head, to: line.to, insert },
    selection: { anchor: range.head + 1 + inner.length },
    userEvent: "input",
    scrollIntoView: true,
  });
  return true;
};

/** Closing pairs for LaTeX: `(`, `[`, `{` and `$` insert their partner (not after a
 *  backslash), typing it steps over it, Backspace in an empty pair deletes both; Enter after
 *  an open `\begin{name}` adds its `\end{name}`. */
export function latexClosing(): Extension {
  return [
    EditorState.languageData.of(() => [{ closeBrackets: { brackets: BRACKETS, before: ")]}$:;,." } }]),
    Prec.high(escapedInput),
    closeBrackets(),
    Prec.high(keymap.of([{ key: "Enter", run: closeEnvironment }, ...closeBracketsKeymap])),
  ];
}
