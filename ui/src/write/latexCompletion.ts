/** Suggestions of LaTeX commands in the editor: the common ones (`latexCommands.ts`, each with
 *  a description) and those the project defines itself. The list opens after `\`, inside
 *  `\begin{`, or on Ctrl+Space; never in a comment. */
import {
  autocompletion,
  closeCompletion,
  completionStatus,
  pickedCompletion,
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
import { bibEntries, labelsIn, type ProjectSources } from "./projectSources";

export type CompletionKind = "command" | "environment" | "project" | "ref" | "cite" | "file";

export interface LatexCompletionOptions {
  /** Description of an entry from its key (i18n). */
  describe: (key: string) => string;
  /** Kind mark (i18n). */
  kindMark: (kind: CompletionKind) => string;
  /** "n arguments" (i18n), shown beside a project command that takes some. */
  args: (count: number) => string;
  /** The other project files: definitions, labels, citation keys and paths are taken from them
   *  (read each time the list opens). */
  project: () => ProjectSources;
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

/** `template` with a last stop after it, so Tab leaves the braces once the fields are filled:
 *  `\textbf{${}}` becomes `\textbf{${1}}${0}`. Templates without fields are kept. */
export function withExit(template: string): string {
  if (!template.includes("${}")) return template;
  let n = 0;
  return `${template.replace(/\$\{\}/g, () => `\${${++n}}`)}\${0}`;
}

/** Parses the snippet only when it is chosen, not each time the list opens. */
function lazySnippet(template: string): Completion["apply"] {
  return (view, completion, from, to) => snippet(template)(view, completion, from, to);
}

/** Commands whose braces take a label, a key or a path: choosing one lists those next. */
const LISTS_INSIDE = new Set(["ref", "eqref", "autoref", "cref", "Cref", "pageref", "nameref", "vref",
  "cite", "citep", "citet", "citealp", "citeauthor", "citeyear", "nocite", "parencite", "textcite",
  "autocite", "footcite", "includegraphics", "input", "include", "subfile"]);

/** The snippet, then the list of what goes in its braces. */
function listingSnippet(template: string): Completion["apply"] {
  return (view, completion, from, to) => {
    snippet(template)(view, completion, from, to);
    startCompletion(view);
  };
}

/** `\begin` inserts `\begin{}` and lists the environments to fill it with. */
function beginApply(template: string): Completion["apply"] {
  return (view, completion, from, to) => {
    snippet(template)(view, completion, from, to);
    startCompletion(view);
  };
}

/** Where the name in the `\end{name}` closing the environment opened before `after` starts,
 *  nested ones of the same name counted; null when it is not closed. */
export function matchingEnd(text: string, after: number, name: string): number | null {
  const begin = `\\begin{${name}}`;
  const end = `\\end{${name}}`;
  let depth = 1;
  for (let i = after; i < text.length; i++) {
    if (text.startsWith(begin, i)) depth++;
    else if (text.startsWith(end, i) && --depth === 0) return i + "\\end{".length;
  }
  return null;
}

/** An environment chosen inside `\begin{`. Over an existing, closed name, the name is changed
 *  in both `\begin` and its `\end`; otherwise the whole frame goes in, over the rest of a name
 *  and the `}` already after the cursor. */
function environmentApply(name: string, template: string): Completion["apply"] {
  return (view, completion, from, to) => {
    const { state } = view;
    const rest = /^[A-Za-z*]*\}/.exec(state.sliceDoc(to, to + 64))?.[0] ?? "";
    const old = state.sliceDoc(from, to) + rest.slice(0, -1);
    const closing = rest && old ? matchingEnd(state.doc.toString(), to + rest.length, old) : null;
    if (closing === null) {
      snippet(template)(view, completion, from, to + rest.length);
      return;
    }
    view.dispatch({
      changes: [
        { from, to: to + rest.length - 1, insert: name },
        { from: closing, to: closing + old.length, insert: name },
      ],
      selection: { anchor: from + name.length + 1 },
      annotations: pickedCompletion.of(completion),
      userEvent: "input.complete",
    });
  };
}

function entryOption(entry: LatexEntry, options: LatexCompletionOptions, inMath: boolean): Completion {
  const label = entry.kind === "environment" ? `${BEGIN}${entry.name}}` : `\\${entry.name}`;
  const option: Completion = {
    label,
    detail: options.describe(entry.key),
    type: entry.kind,
    apply:
      entry.kind === "command" && entry.name === "begin"
        ? beginApply(entry.snippet)
        : entry.kind === "command" && LISTS_INSIDE.has(entry.name)
          ? listingSnippet(withExit(entry.snippet))
          : lazySnippet(withExit(entry.snippet)),
    ...(inMath && entry.math ? { boost: 1 } : {}),
  };
  if (entry.snippet === label) PLAIN.add(option);
  return option;
}

/** Lines looked at around the cursor for math: math never runs across a blank line. */
const PARAGRAPH_LINES = 300;

/** The paragraph around `pos` (up to the blank lines before and after it), as `[from, to)`. */
export function paragraphAround(state: EditorState, pos: number): [number, number] {
  const { doc } = state;
  const here = doc.lineAt(pos).number;
  let first = here;
  while (first > 1 && here - first < PARAGRAPH_LINES && doc.line(first - 1).text.trim() !== "") first--;
  let last = here;
  while (last < doc.lines && last - here < PARAGRAPH_LINES && doc.line(last + 1).text.trim() !== "") last++;
  return [doc.line(first).from, doc.line(last).to];
}

/** Whether `from` (where the word being typed starts, up to the cursor `to`) is inside math. The
 *  word is left out: a lone `\` just typed before a closing `$` would read as an escaped dollar. */
function mathAt(state: EditorState, from: number, to: number): boolean {
  const [start, end] = paragraphAround(state, to);
  const text = state.sliceDoc(start, from) + " ".repeat(to - from) + state.sliceDoc(to, end);
  const at = from - start;
  return mathRanges(text).some(([a, b]) => a < at && at < b);
}

/** What `read` found in a file, kept while its text does not change (one cache per reader):
 *  only the last text of each path is kept, so old versions do not pile up. */
function cached<T>(read: (text: string) => T): (path: string, text: string) => T {
  const seen = new Map<string, { text: string; found: T }>();
  return (path, text) => {
    const last = seen.get(path);
    if (last?.text === text) return last.found;
    if (!last && seen.size > 400) seen.clear();
    const found = read(text);
    seen.set(path, { text, found });
    return found;
  };
}

const definitionsOf = cached(definedCommands);
const labelsOf = cached(labelsIn);
const bibOf = cached(bibEntries);

function commandOptions(context: CompletionContext, options: LatexCompletionOptions, from: number): Completion[] {
  const { state, pos } = context;
  const inMath = mathAt(state, from, pos);
  const list = LATEX_ENTRIES.map((entry) => entryOption(entry, options, inMath));
  const known = new Set(LATEX_ENTRIES.filter((e) => e.kind === "command").map((e) => e.name));
  // The word being typed is left out, so a definition being written does not offer its own name.
  const text = state.sliceDoc(0, from) + " ".repeat(pos - from) + state.sliceDoc(pos);
  const others = options.project().texts.filter((t) => t.path.endsWith(".tex"));
  const defined = [...definedCommands(text), ...others.flatMap((t) => definitionsOf(t.path, t.text))];
  for (const { name, args } of defined) {
    if (known.has(name)) continue;
    known.add(name);
    const option: Completion = {
      label: `\\${name}`,
      type: "project",
      apply: lazySnippet(withExit(`\\${name}${"{${}}".repeat(args)}`)),
      ...(args > 0 ? { detail: options.args(args) } : {}),
    };
    if (args === 0) PLAIN.add(option);
    list.push(option);
  }
  return list;
}

const REF_COMMANDS = new Set(["ref", "eqref", "autoref", "cref", "Cref", "pageref", "nameref", "vref"]);
const CITE_COMMANDS = new Set([
  "cite", "citep", "citet", "citealp", "citeauthor", "citeyear", "nocite",
  "parencite", "textcite", "autocite", "footcite",
]);

/** The rest of a key, label or path after the cursor. */
const KEY_REST = /^[^,{}\s\\]*/;

/** A label, key or path chosen inside braces replaces the whole one the cursor is in, not only
 *  its start. The result itself ends at the cursor, so the list is filtered by what was typed. */
const replaceKey: Completion["apply"] = (view, completion, from, to) => {
  const rest = KEY_REST.exec(view.state.sliceDoc(to, view.state.doc.lineAt(to).to))?.[0] ?? "";
  view.dispatch({
    changes: { from, to: to + rest.length, insert: completion.label },
    selection: { anchor: from + completion.label.length },
    annotations: pickedCompletion.of(completion),
    userEvent: "input.complete",
  });
};

/** A command and the braces being typed in, up to the cursor: `\cite[p.~2]{a, b` */
const ARGUMENT = /\\([A-Za-z]+)\*?(?:\[[^\]\n]*\])*\{([^{}\n]*)$/;

/** Suggestions inside the braces of `\ref`, `\cite`, `\includegraphics`, `\input`... from the
 *  open text (the part being typed left out) and the other project files. */
function argumentOptions(
  name: string,
  state: EditorState,
  from: number,
  pos: number,
  options: LatexCompletionOptions,
): Completion[] | null {
  const project = options.project();
  const plain = (label: string, type: CompletionKind, detail?: string): Completion => ({
    label,
    type,
    apply: replaceKey,
    ...(detail ? { detail } : {}),
  });
  const unique = (list: Completion[]) => {
    const seen = new Set<string>();
    return list.filter((o) => !seen.has(o.label) && seen.add(o.label));
  };
  if (REF_COMMANDS.has(name)) {
    const own = state.sliceDoc(0, from) + " ".repeat(pos - from) + state.sliceDoc(pos);
    return unique([
      ...labelsIn(own).map((l) => plain(l, "ref")),
      ...project.texts
        .filter((t) => t.path.endsWith(".tex"))
        .flatMap((t) => labelsOf(t.path, t.text).map((l) => plain(l, "ref", t.path))),
    ]);
  }
  if (CITE_COMMANDS.has(name)) {
    return unique(
      project.texts
        .filter((t) => t.path.endsWith(".bib"))
        .flatMap((t) => bibOf(t.path, t.text).map((e) => plain(e.key, "cite", e.title))),
    );
  }
  if (name === "includegraphics") return project.images.map((p) => plain(p, "file"));
  if (name === "input" || name === "subfile") return project.texFiles.map((p) => plain(p, "file"));
  if (name === "include") return project.texFiles.map((p) => plain(p.replace(/\.tex$/, ""), "file"));
  return null;
}

/** The completion source for the LaTeX editor. */
export function latexCompletionSource(options: LatexCompletionOptions): CompletionSource {
  return (context: CompletionContext): CompletionResult | null => {
    const { state, pos } = context;
    const line = state.doc.lineAt(pos);
    const before = line.text.slice(0, pos - line.from);
    if (inComment(before)) return null;

    const argument = ARGUMENT.exec(before);
    if (argument && !escaped(before, argument.index)) {
      const inside = argument[2] ?? "";
      const part = inside.slice(inside.lastIndexOf(",") + 1).trimStart();
      const found = part.includes("\\") ? null : argumentOptions(argument[1] ?? "", state, pos - part.length, pos, options);
      if (found) return { from: pos - part.length, validFor: /^[^,{}\s\\]*$/, options: found };
    }

    const begin = BEGIN_WORD.exec(before);
    if (begin && !escaped(before, begin.index)) {
      return {
        from: line.from + begin.index + BEGIN.length,
        validFor: /^[A-Za-z*]*$/,
        options: LATEX_ENTRIES.filter((e) => e.kind === "environment").map((entry) => ({
          label: entry.name,
          detail: options.describe(entry.key),
          type: "environment",
          apply: environmentApply(entry.name, withExit(entry.snippet.slice(BEGIN.length))),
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
