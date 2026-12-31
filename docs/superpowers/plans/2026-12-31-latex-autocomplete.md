# LaTeX command suggestions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A suggestion list in the LaTeX editor for commands and environments, each with a short description, so a forgotten command can be found and inserted.

**Architecture:** A hand-written list of common LaTeX entries (`latexCommands.ts`) with i18n descriptions; a pure CodeMirror completion source (`latexCompletion.ts`) over it plus commands the project defines; `LatexEditor` adds `@codemirror/autocomplete` with that source unless read-only; `EditorPane` reads the project's main file so its `\newcommand`s are offered in other files.

**Tech Stack:** React, TypeScript, CodeMirror 6 (`@codemirror/autocomplete` new), i18next, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-31-latex-autocomplete-design.md`

## Global Constraints

- New dependency `@codemirror/autocomplete` (MIT); no other new dependency.
- Colours only from the tokens in `styles.css` (`--ink`, `--muted`, `--paper`, `--line-edge`, `--editor-selection`…); the kind of an entry is a text mark, never colour alone.
- Every user-visible string through i18n, in both `ui/src/locales/vi.json` and `en.json`.
- The list opens only after `\`, inside `\begin{`, or on Ctrl+Space; never while typing plain text.
- Enter makes a new line when no list is open; Esc closes the list.
- No completion in a read-only editor.
- No network, no LLM. Run `pnpm lint`, `pnpm typecheck`, `pnpm test` in `ui/` before done.

## Review Focus

- `\\` (line break) just typed: the second backslash must not open the list (odd run of backslashes only). Test in Task 2.
- Cursor after an unescaped `%` on the line (a comment): nothing offered; `50\%` is not a comment. Test in Task 2.
- `\begin{fig|}` with a `}` already after the cursor: choosing `figure` must not leave `}}`. Test in Task 2.
- A project `\renewcommand{\vec}` of a built-in name: one entry, the built-in with its description. Test in Task 2.
- The main file cannot be read (deleted, too large): the editor still opens and offers built-ins. Test in Task 3.

---

### Task 1: The command list and its descriptions

**Files:**
- Modify: `ui/package.json` (via `pnpm add @codemirror/autocomplete`)
- Create: `ui/src/write/latexCommands.ts`
- Modify: `ui/src/locales/vi.json`, `ui/src/locales/en.json` (new `write.cmd` object, new `write.complete` object)
- Test: `ui/src/write/latexCommands.test.ts`

**Interfaces:**
- Produces:
  ```ts
  export type LatexGroup = "text" | "structure" | "list" | "math" | "symbol" | "table" | "figure" | "reference" | "spacing" | "document";
  export interface LatexEntry {
    /** Without the backslash: "textbf"; for an environment its name: "itemize". */
    name: string;
    kind: "command" | "environment";
    /** CodeMirror snippet template inserted in place of the typed `\word`
     *  (environments: the whole `\begin{x}…\end{x}`), e.g. "\\textbf{${}}". */
    snippet: string;
    group: LatexGroup;
    /** i18n key under `write.cmd.` for the description. */
    key: string;
    /** Ranked first inside math. */
    math?: boolean;
  }
  export const LATEX_ENTRIES: readonly LatexEntry[];
  ```
  i18n: `write.cmd.<key>` (descriptions), `write.complete.command`, `write.complete.environment`, `write.complete.project` (kind marks, short: vi "lệnh" / "khối" / "dự án", en "cmd" / "env" / "proj"), `write.complete.label` (aria label of the list: vi "Gợi ý lệnh LaTeX", en "LaTeX suggestions").

- [ ] **Step 1: Add the dependency**

Run: `cd ui && pnpm add @codemirror/autocomplete` — Expected: `package.json` lists `@codemirror/autocomplete` `^6.x`, lockfile updated.

- [ ] **Step 2: Write the failing test** `latexCommands.test.ts`

```ts
it("has 200 to 300 entries with unique names per kind", ...)       // length in [200, 300]; no duplicate `${kind}:${name}`
it("describes every entry in both languages", ...)                 // vi.write.cmd[key] and en.write.cmd[key] are non-empty strings for every entry; no unused keys in either
it("covers the commands people forget most", ...)                  // names include textbf, emph, section, subsection, frac, sqrt, alpha, cite, ref, label, includegraphics, caption, footnote, url; environments include itemize, enumerate, figure, table, tabular, equation, align
it("inserts braces with the cursor inside", ...)                   // entry textbf has snippet "\\textbf{${}}"; frac "\\frac{${}}{${}}"
it("inserts the whole environment frame", ...)                     // itemize snippet starts "\\begin{itemize}" and ends "\\end{itemize}"; every environment snippet contains `\\end{${name}}`
it("marks math entries", ...)                                      // frac, alpha, sum have math: true; textbf does not
```

- [ ] **Step 3: Run it** — `cd ui && pnpm vitest run src/write/latexCommands.test.ts` — Expected: FAIL, module not found.

- [ ] **Step 4: Write `LATEX_ENTRIES` and the descriptions**

Groups as in `LatexGroup`; common in papers (text style, sectioning, lists, `amsmath` math: fractions, roots, Greek letters, operators, accents, arrows, relations, `align`/`gather`/`cases`/matrices; tables with `booktabs` rules; figures; `\cite`/`\ref`/`\eqref`/`\label`/`\url`/`\href`; spacing; `\documentclass`/`\usepackage`/`\maketitle`). Descriptions one line, plain words (vi "chữ đậm", en "bold text"). Keys camelCase, e.g. `textbf`, `envItemize`.

- [ ] **Step 5: Run it** — same command — Expected: PASS.

- [ ] **Step 6: Commit** — `git add ui/package.json ui/pnpm-lock.yaml ui/src/write/latexCommands.ts ui/src/write/latexCommands.test.ts ui/src/locales/*.json && git commit -m "feat(ui): list of LaTeX commands with descriptions"`

### Task 2: The completion source

**Files:**
- Create: `ui/src/write/latexCompletion.ts`
- Test: `ui/src/write/latexCompletion.test.ts`

**Interfaces:**
- Consumes: `LATEX_ENTRIES`, `LatexEntry` (Task 1); `mathRanges(text)` from `latexLanguage.ts`.
- Produces:
  ```ts
  /** Commands defined in `text` by \newcommand, \renewcommand, \providecommand (with or without
   *  braces around the name, optional [n] argument count), \DeclareMathOperator(*), \def.
   *  Definitions in comments are skipped. */
  export function definedCommands(text: string): { name: string; args: number }[];
  export interface LatexCompletionOptions {
    /** Description of an entry from its key (i18n). */
    describe: (key: string) => string;
    /** Kind mark (i18n) for "command" | "environment" | "project". */
    kindMark: (kind: "command" | "environment" | "project") => string;
    /** Text of other project files to look for definitions in (read each time the list opens). */
    otherText: () => string;
  }
  export function latexCompletionSource(options: LatexCompletionOptions): CompletionSource;
  /** autocompletion({ override: [source], icons: false, addToOptions: kind mark at position 10 }). */
  export function latexAutocomplete(options: LatexCompletionOptions): Extension;
  ```
  Each `Completion`: `label` "\textbf" (environments in the `\` list: "\begin{itemize}"; inside `\begin{`: "itemize"), `detail` = description, `type` = kind, `apply` = `snippet(entry.snippet)`, `boost` 1 for math entries when the cursor is inside a math range.

- [ ] **Step 1: Write the failing tests** — run the source on `new CompletionContext(EditorState.create({ doc }), pos, explicit)` with `describe: (k) => "d:" + k`, `kindMark: (k) => k`, `otherText: () => ""`; helper `labels(doc, explicit = false)` with the cursor at `|`.

```ts
it("offers commands after a backslash", ...)                 // "a \\|": result.from at the backslash; labels include "\\textbf", "\\begin{itemize}"
it("narrows by what is typed, in any order of letters", ...)  // "\\tbf|": result non-null, `validFor` lets the package filter (assert from/to and that "\\textbf" is in options)
it("offers nothing in plain text unless asked", ...)          // "hello|" → null; explicit → options at from = pos
it("offers nothing after a line break \\\\", ...)            // "a \\\\|" → null; "a \\\\\\|" → commands
it("offers nothing in a comment", ...)                        // "% note \\|" → null; "50\\% and \\|" → commands
it("offers environments inside \\begin{", ...)               // "\\begin{fi|": from after "{"; labels include "figure"; apply inserts "figure}…\\end{figure}"
it("does not double a closing brace", ...)                    // "\\begin{fi|}": result.to covers the "}"
it("adds commands the project defines", ...)                  // doc "\\newcommand{\\R}{\\mathbb{R}}\n\\|" → "\\R" with type "project"; otherText "\\newcommand\\vect[1]{…}" → "\\vect" whose snippet has one {}
it("keeps one entry for a redefined built-in", ...)           // "\\renewcommand{\\vec}[1]{…}\n\\|" → exactly one "\\vec", type "command"
it("ranks math commands first in math", ...)                  // "$\\|$": option "\\frac" has boost 1; outside math boost 0/undefined
describe("definedCommands", ...)                              // [n] counts, \DeclareMathOperator*{\argmax}, \def\x, commented "% \\newcommand{\\y}" skipped
```

- [ ] **Step 2: Run** — `cd ui && pnpm vitest run src/write/latexCompletion.test.ts` — Expected: FAIL, module not found.

- [ ] **Step 3: Implement** in `latexCompletion.ts` as specified above. A backslash opens the list only when the run of backslashes ending at it is odd; a comment is an unescaped `%` before the cursor on its line. Project commands: `definedCommands(doc) ∪ definedCommands(otherText())`, minus names in `LATEX_ENTRIES`, snippet `\name` + `{${}}` × args.

- [ ] **Step 4: Run** — same command — Expected: PASS.

- [ ] **Step 5: Commit** — `git commit -m "feat(ui): completion source for LaTeX commands"`

### Task 3: In the editor

**Files:**
- Modify: `ui/src/write/LatexEditor.tsx` (prop `otherText?: string`; add `latexAutocomplete` unless `readOnly`)
- Modify: `ui/src/write/EditorPane.tsx` (prop `mainFile?: string | null`; read it with `readProjectFile(projectId, mainFile)` when it is not `path`, pass to `LatexEditor` as `otherText`; on failure pass `""`)
- Modify: `ui/src/App.tsx:1549` (pass `mainFile={projectMeta?.main_file ?? null}`)
- Modify: `ui/src/styles.css` (`.latex-editor .cm-tooltip-autocomplete` and its parts, after line ~2193)
- Modify: `architecture.md` (one line where the UI editor is described)
- Test: `ui/src/write/LatexEditor.test.tsx`, `ui/src/write/EditorPane.test.tsx`

**Interfaces:**
- Consumes: `latexAutocomplete(options)` (Task 2); `readProjectFile(projectId: string, path: string): Promise<string>` (`ui/src/api/commands.ts:345`).
- Produces: `LatexEditor` prop `otherText?: string` (read through a ref, so a later value is used the next time the list opens); `EditorPane` prop `mainFile?: string | null`.

- [ ] **Step 1: Write the failing tests**

```ts
// LatexEditor.test.tsx
it("opens suggestions after a backslash", ...)        // type "\\textb" into the editor (view.dispatch with userEvent "input.type"), await `.cm-tooltip-autocomplete` containing "\\textbf" and its vi description
it("has no suggestions when read-only", ...)          // readOnly editor: completionStatus(view.state) is null after Ctrl+Space (startCompletion)
it("offers commands from otherText", ...)             // otherText "\\newcommand{\\R}{x}": "\\R" listed
// EditorPane.test.tsx
it("reads the main file for definitions", ...)        // readProjectFile mocked → called with (projectId, "main.tex") when path is "sec/intro.tex"; not called when path is "main.tex"
it("still opens when the main file cannot be read", ...) // readProjectFile rejects → editor rendered, no error shown
```

- [ ] **Step 2: Run** — `cd ui && pnpm vitest run src/write/LatexEditor.test.tsx src/write/EditorPane.test.tsx` — Expected: the new tests FAIL.

- [ ] **Step 3: Implement** the props and wiring above; `describe = (k) => t(\`write.cmd.${k}\`)`, `kindMark = (k) => t(\`write.complete.${k}\`)`; the list's `aria-label` via `t("write.complete.label")` (`EditorView.contentAttributes` already set; use the package's `tooltipClass`/DOM as available). Style: `--paper` ground, `--rule` or `--edge` border, selected row `--editor-selection`, description `--muted`, kind mark in a small outlined box.

- [ ] **Step 4: Run** — same command — Expected: PASS. Then `cd ui && pnpm lint && pnpm typecheck && pnpm test` — Expected: all pass.

- [ ] **Step 5: Commit** — `git commit -m "feat(ui): LaTeX command suggestions in the editor"`
