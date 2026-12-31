/** Suggestions of LaTeX commands in the editor: the common ones (`latexCommands.ts`, each with
 *  a description) and those the project defines itself. The list opens after `\`, inside
 *  `\begin{`, or on Ctrl+Space; never in a comment. */
import {
  autocompletion,
  snippet,
  type Completion,
  type CompletionContext,
  type CompletionResult,
  type CompletionSource,
} from "@codemirror/autocomplete";
import type { Extension } from "@codemirror/state";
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

const COMMAND_WORD = /\\[A-Za-z]*\*?$/;
const BEGIN_WORD = /\\begin\{[A-Za-z*]*$/;
const BEGIN = "\\begin{";

function entryOption(entry: LatexEntry, options: LatexCompletionOptions, inMath: boolean): Completion {
  return {
    label: entry.kind === "environment" ? `${BEGIN}${entry.name}}` : `\\${entry.name}`,
    detail: options.describe(entry.key),
    type: entry.kind,
    apply: snippet(entry.snippet),
    ...(inMath && entry.math ? { boost: 1 } : {}),
  };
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
    list.push({ label: `\\${name}`, type: "project", apply: snippet(`\\${name}${"{${}}".repeat(args)}`) });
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
      const from = line.from + begin.index + BEGIN.length;
      const to = state.sliceDoc(pos, pos + 1) === "}" ? pos + 1 : pos;
      return {
        from,
        to,
        validFor: /^[A-Za-z*]*$/,
        options: LATEX_ENTRIES.filter((e) => e.kind === "environment").map((entry) => ({
          label: entry.name,
          detail: options.describe(entry.key),
          type: "environment",
          apply: snippet(entry.snippet.slice(BEGIN.length)),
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
    if (!context.explicit) return null;
    return { from: pos, validFor: /^(\\[A-Za-z]*\*?)?$/, options: commandOptions(context, options, pos) };
  };
}

/** The suggestions as an editor extension: the package's popup, a kind mark before each name. */
export function latexAutocomplete(options: LatexCompletionOptions): Extension {
  return autocompletion({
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
  });
}
