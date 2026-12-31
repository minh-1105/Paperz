/** Suggestions of LaTeX commands in the editor: the common ones (`latexCommands.ts`, each with
 *  a description) and those the project defines itself. The list opens after `\`, inside
 *  `\begin{`, or on Ctrl+Space; never in a comment. */
import {
  autocompletion,
  closeCompletion,
  completionStatus,
  selectedCompletion,
  snippet,
  startCompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
  type CompletionSource,
} from "@codemirror/autocomplete";
import { Prec, StateEffect, StateField, type EditorState, type Extension } from "@codemirror/state";
import { keymap, type EditorView } from "@codemirror/view";
import { LATEX_ENTRIES, type LatexEntry } from "./latexCommands";
import { maskComments, mathRanges } from "./latexLanguage";

export type CompletionKind = "command" | "environment" | "project";

export interface LatexCompletionOptions {
  /** Description of an entry from its key (i18n). */
  describe: (key: string) => string;
  /** Kind mark (i18n). */
  kindMark: (kind: CompletionKind) => string;
  /** Text of other project files to look for definitions in (read each time the list opens). */
  otherText: () => string;
}

const DEFINITION = new RegExp(
  [
    // \newcommand{\x}[n], \renewcommand\x, \providecommand*{\x}
    "\\\\(?:new|renew|provide)command\\*?\\s*(?:\\{\\s*\\\\([A-Za-z@]+)\\s*\\}|\\\\([A-Za-z@]+))\\s*(?:\\[(\\d)\\])?",
    "\\\\DeclareMathOperator\\*?\\s*\\{\\s*\\\\([A-Za-z@]+)\\s*\\}",
    "\\\\def\\s*\\\\([A-Za-z@]+)((?:#\\d)*)",
  ].join("|"),
  "g",
);

/** Commands defined in `text` by \newcommand, \renewcommand, \providecommand (with or without
 *  braces around the name, optional [n] argument count), \DeclareMathOperator(*), \def.
 *  Definitions in comments are skipped. */
export function definedCommands(text: string): { name: string; args: number }[] {
  const found: { name: string; args: number }[] = [];
  for (const m of maskComments(text).matchAll(DEFINITION)) {
    const name = m[1] ?? m[2] ?? m[4] ?? m[5];
    if (!name) continue;
    const args = m[3] ? Number(m[3]) : m[6] ? m[6].length / 2 : 0;
    found.push({ name, args });
  }
  return found;
}

/** Whether `before` (a line up to the cursor) has an unescaped `%`. */
function inComment(before: string): boolean {
  for (let i = 0; i < before.length; i++) {
    if (before[i] === "\\") i++;
    else if (before[i] === "%") return true;
  }
  return false;
}

/** Whether the backslash at `at` in `line` is itself escaped (`\\`). */
function escaped(line: string, at: number): boolean {
  let n = 0;
  for (let i = at - 1; i >= 0 && line[i] === "\\"; i--) n++;
  return n % 2 === 1;
}

/** Where Ctrl+Space last asked for the list. The package asks again, still "explicit", each time
 *  what is typed stops matching; only a request at this very place offers the whole list. */
const askAt = StateEffect.define<number>();
const askedAt = StateField.define<number | null>({
  create: () => null,
  update(at, tr) {
    for (const effect of tr.effects) if (effect.is(askAt)) return effect.value;
    return at === null ? null : tr.changes.mapPos(at);
  },
});

function askedHere(state: EditorState, pos: number): boolean {
  const at = state.field(askedAt, false);
  // Without the field (the source run on its own), an explicit request is taken as asked.
  return at === undefined || at === pos;
}

/** Commands inserted as they are, with nothing to fill in: Enter after one typed out in full
 *  makes a new line instead of choosing it again. */
const PLAIN = new WeakSet<Completion>();

const COMMAND_WORD = /\\[A-Za-z]*\*?$/;
const BEGIN_WORD = /\\begin\{[A-Za-z*]*$/;
const BEGIN = "\\begin{";

/** `\begin` inserts `\begin{}` and lists the environments to fill it with. */
function beginApply(template: string): Completion["apply"] {
  const insert = snippet(template);
  return (view, completion, from, to) => {
    insert(view, completion, from, to);
    startCompletion(view);
  };
}

/** An environment's name and frame, over a `}` already after the cursor. */
function environmentApply(template: string): Completion["apply"] {
  const insert = snippet(template);
  return (view, completion, from, to) => {
    const end = view.state.sliceDoc(to, to + 1) === "}" ? to + 1 : to;
    insert(view, completion, from, end);
  };
}

function entryOption(entry: LatexEntry, options: LatexCompletionOptions, inMath: boolean): Completion {
  const label = entry.kind === "environment" ? `${BEGIN}${entry.name}}` : `\\${entry.name}`;
  const option: Completion = {
    label,
    detail: options.describe(entry.key),
    type: entry.kind,
    apply: entry.kind === "command" && entry.name === "begin" ? beginApply(entry.snippet) : snippet(entry.snippet),
    ...(inMath && entry.math ? { boost: 1 } : {}),
  };
  if (entry.snippet === label) PLAIN.add(option);
  return option;
}

/** Whether `at` is inside math, the word being typed (`from`…`to`) left out: a lone `\` just
 *  typed before a closing `$` would otherwise read as an escaped dollar. */
function mathAt(text: string, from: number, to: number): boolean {
  const masked = text.slice(0, from) + " ".repeat(to - from) + text.slice(to);
  return mathRanges(masked).some(([start, end]) => start < from && from < end);
}

function commandOptions(context: CompletionContext, options: LatexCompletionOptions, from: number): Completion[] {
  const { state, pos } = context;
  const inMath = mathAt(state.doc.toString(), from, pos);
  const list = LATEX_ENTRIES.map((entry) => entryOption(entry, options, inMath));
  const known = new Set(LATEX_ENTRIES.filter((e) => e.kind === "command").map((e) => e.name));
  for (const { name, args } of [...definedCommands(state.doc.toString()), ...definedCommands(options.otherText())]) {
    if (known.has(name)) continue;
    known.add(name);
    const option: Completion = { label: `\\${name}`, type: "project", apply: snippet(`\\${name}${"{${}}".repeat(args)}`) };
    if (args === 0) PLAIN.add(option);
    list.push(option);
  }
  return list;
}

/** The completion source for the LaTeX editor. */
export function latexCompletionSource(options: LatexCompletionOptions): CompletionSource {
  return (context: CompletionContext): CompletionResult | null => {
    const { state, pos } = context;
    const line = state.doc.lineAt(pos);
    const before = line.text.slice(0, pos - line.from);
    if (inComment(before)) return null;

    const begin = BEGIN_WORD.exec(before);
    if (begin && !escaped(before, begin.index)) {
      return {
        from: line.from + begin.index + BEGIN.length,
        validFor: /^[A-Za-z*]*$/,
        options: LATEX_ENTRIES.filter((e) => e.kind === "environment").map((entry) => ({
          label: entry.name,
          detail: options.describe(entry.key),
          type: "environment",
          apply: environmentApply(entry.snippet.slice(BEGIN.length)),
        })),
      };
    }

    const word = COMMAND_WORD.exec(before);
    if (word && !escaped(before, word.index)) {
      return {
        from: line.from + word.index,
        validFor: /^\\[A-Za-z]*\*?$/,
        options: commandOptions(context, options, line.from + word.index),
      };
    }
    if (!context.explicit || !askedHere(state, pos)) return null;
    return { from: pos, validFor: /^(\\[A-Za-z]*\*?)?$/, options: commandOptions(context, options, pos) };
  };
}

/** Ctrl+Space, remembering where it was pressed. */
function ask(view: EditorView): boolean {
  view.dispatch({ effects: askAt.of(view.state.selection.main.head) });
  return startCompletion(view);
}

/** Enter right after a plain command typed out in full: close the list, let the line break. */
function enterAfterPlain(view: EditorView): boolean {
  if (completionStatus(view.state) !== "active") return false;
  const picked = selectedCompletion(view.state);
  if (!picked || !PLAIN.has(picked)) return false;
  const { head } = view.state.selection.main;
  if (view.state.sliceDoc(head - picked.label.length, head) !== picked.label) return false;
  closeCompletion(view);
  return false;
}

/** The suggestions as an editor extension: the package's popup, a kind mark before each name. */
export function latexAutocomplete(options: LatexCompletionOptions): Extension {
  // Ahead of the package's own keys, which share the highest precedence.
  const keys = Prec.highest(
    keymap.of([
      { key: "Ctrl-Space", run: ask },
      { mac: "Alt-`", run: ask },
      { key: "Enter", run: enterAfterPlain },
    ]),
  );
  return [askedAt, keys, autocompletion({
    override: [latexCompletionSource(options)],
    icons: false,
    tooltipClass: () => "cm-latex-complete",
    addToOptions: [
      {
        position: 10,
        render: (completion) => {
          const mark = document.createElement("span");
          mark.className = "cm-latex-kind";
          mark.textContent = options.kindMark((completion.type ?? "command") as CompletionKind);
          return mark;
        },
      },
    ],
  })];
}
