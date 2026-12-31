# Suggestions inside braces and math preview: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Suggest labels, citation keys, image and `.tex` paths inside the braces of the commands that take them, suggest `\newcommand`s of every project file, and preview math at the cursor with KaTeX (with an off switch).

**Architecture:** `EditorPane` reads every project `.tex`/`.bib` file from the tree (`useProjectSources`) and hands a getter to `LatexEditor`; the completion source gains an argument context ahead of the command one. The preview is a CodeMirror state field providing a tooltip, configured through a `Compartment` from a stored setting.

**Tech Stack:** TypeScript, React, CodeMirror 6 (`@codemirror/autocomplete`, `@codemirror/view`), KaTeX, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-31-editor-refs-and-math-preview-design.md`

## Global Constraints

- No new dependency.
- Every visible string through i18n, in `ui/src/locales/vi.json` and `en.json`.
- Colours only from `styles.css` tokens; KaTeX errors as plain text, not red.
- Files over 1 MB skipped, at most 200 files read; read-only (original) files skipped.
- `localStorage` key `paperz.mathPreview`, `"0"` = off, anything else on.
- Files written LF.

## Review Focus

1. A `\cite{` whose `}` is already after the cursor (`\cite{ab|}`): the list must open and choosing must not double the brace.
2. `\ref{` inside a comment, or after `\\ref`: no list.
3. A `.bib` entry with braces or quotes in the title, or `@String{…}`: title read, string skipped, no crash.
4. Math preview of an unfinished formula (`$\frac{a`) while typing: an error text, never a throw.
5. Turning the preview off in Settings while an editor is open: the box goes away without reopening the file.

---

### Task 1: Project sources and label/key/path parsing

**Files:**
- Create: `ui/src/write/projectSources.ts`, `ui/src/write/projectSources.test.ts`
- Modify: `ui/src/write/EditorPane.tsx` (replace `useMainText`), `ui/src/App.tsx` (pass `tree`)

**Interfaces:**
- Produces:
  - `interface ProjectSources { texts: { path: string; text: string }[]; images: string[]; texFiles: string[] }`
  - `labelsIn(text: string): string[]` (comments masked, order kept)
  - `bibEntries(text: string): { key: string; title: string }[]` (skips `@comment`, `@string`, `@preamble`, any case; title from `title = {…}` with nested braces, or `"…"`, whitespace collapsed, outer braces stripped; `""` when none)
  - `IMAGE_EXTENSIONS = [".png", ".jpg", ".jpeg", ".pdf", ".eps", ".svg"]`
  - `useProjectSources(projectId: string, tree: FileEntry[], path: string | null): ProjectSources`
  - `EditorPane` prop `tree?: FileEntry[]` (drops `mainFile`)

- [ ] **Step 1:** Tests: `labelsIn("\\label{a} % \\label{b}\n\\label{ fig:x }")` → `["a", "fig:x"]`; `bibEntries` on `@article{k1,\n title = {A {B} c},}\n@String{x = "y"}\n@book{k2, title="Q"}` → `[{key:"k1",title:"A B c"},{key:"k2",title:"Q"}]`; `@misc{k3, author={z}}` → title `""`.
- [ ] **Step 2:** Run `pnpm vitest run src/write/projectSources.test.ts`: fails (no module).
- [ ] **Step 3:** Implement the parsers, and `useProjectSources`: from `tree`, files (kind `"file"`, not `read_only`, size ≤ 1 MB) ending `.tex` or `.bib`, the open `path` left out, at most 200; read with `readProjectFile`, failures dropped; re-read when `projectId`, `path` or the set of paths/sizes changes; stale results discarded (`live` flag, as `useMainText` did). `images`: tree file paths whose lower-case extension is in `IMAGE_EXTENSIONS`; `texFiles`: all `.tex` paths, open one included.
- [ ] **Step 4:** In `App.tsx` pass `tree={knownTree?.projectId === projectId ? knownTree.entries : NO_ENTRIES}` (a module constant `[]`), remove `mainFile` prop. `EditorPane` passes `project={sources}` to `LatexEditor`.
- [ ] **Step 5:** Run the test, then `pnpm typecheck` (will fail on `LatexEditor` until Task 2: do Task 2's prop change in the same commit if needed).
- [ ] **Step 6:** Commit `feat(ui): read labels, bib keys and images of the project for the editor`.

### Task 2: Argument suggestions and commands of every file

**Files:**
- Modify: `ui/src/write/latexCompletion.ts`, `ui/src/write/LatexEditor.tsx`, `ui/src/write/latexCompletion.test.ts`, locales.

**Interfaces:**
- Consumes: `ProjectSources`, `labelsIn`, `bibEntries` (Task 1).
- Produces: `LatexCompletionOptions.project: () => ProjectSources` replaces `otherText`; `LatexEditor` prop `project?: ProjectSources` replaces `otherText`. New `CompletionKind` values `"label" | "cite" | "file"` with marks `write.complete.label_ref` (vi "nhãn"/en "label"), `write.complete.cite` ("tài liệu"/"reference"), `write.complete.file` ("tệp"/"file").

Argument context (checked after the comment check, before `\begin{`): `before` matches
`/\\([A-Za-z]+)\*?(?:\[[^\]\n]*\])*\{([^{}\n]*)$/`, the backslash not escaped, the name in one of:
- refs: `ref eqref autoref cref Cref pageref nameref vref` → labels of the open text (word being typed blanked out, as `commandOptions` does) then of `project().texts`, deduped; `detail` = file path (open file: the editor's label is not known here, so no detail).
- cites: `cite citep citet citealp citeauthor citeyear nocite parencite textcite autocite footcite` → bib keys, `detail` = title.
- `includegraphics` → `images`.
- `input`, `subfile` → `texFiles`; `include` → `texFiles` without `.tex`.

`from` = start of the last comma part after leading spaces (`\cite{a, b|`); `validFor` `/^[^,{}\s]*$/`; `apply` a plain string (CodeMirror replaces `from..to`; no brace added, so an existing `}` stays single). Commands: `commandOptions` uses `definedCommands` of every `project().texts` text, cached per text.

- [ ] **Step 1:** Tests (with the existing `complete(doc)` helper style in `latexCompletion.test.ts`): `\ref{fi|` lists `fig:a` from a project text and the open text's `eq:b`; `\cite{k1, |` from = after the space, options `k1`,`k2` with detail titles; `\cite{ab|}` choosing gives `\cite{k1}` (one brace); `% \ref{|` → null; `\\ref{|` → null; `\includegraphics[width=3cm]{|` lists `img/a.png`; `\include{|` gives `ch/one` for `ch/one.tex`; a `\newcommand{\foo}` in a project text is offered after `\fo`.
- [ ] **Step 2:** Run: fails.
- [ ] **Step 3:** Implement; update `LatexEditor` (`handlers.current.project`, default empty sources) and `EditorPane`.
- [ ] **Step 4:** `pnpm vitest run src/write` passes; `pnpm typecheck`.
- [ ] **Step 5:** Commit `feat(ui): suggest labels, citation keys and paths inside braces`.

### Task 3: Math preview with an off switch

**Files:**
- Create: `ui/src/write/mathPreview.ts`, `ui/src/write/mathPreview.test.ts`, `ui/src/write/mathPreviewSetting.ts`, `ui/src/settings/EditorSection.tsx`, `ui/src/settings/EditorSection.test.tsx`
- Modify: `ui/src/write/LatexEditor.tsx`, `ui/src/App.tsx` (Settings children), `ui/src/styles.css`, locales, `architecture.md` (Write-mode editor paragraph).

**Interfaces:**
- `mathAtCursor(text: string, pos: number): { from: number; to: number; latex: string; display: boolean } | null`: the `mathRanges` range with `from < pos && pos < to` (the range spans the delimiters, so this is "after the opening one, before the end of the closing one"). `latex` = the body without delimiters; environments `equation(*) displaymath math` → body, display; `align(*)` → `\begin{aligned}body\end{aligned}`; `gather(*)` → `gathered`; `multline(*)` → `gathered`; `$$`, `\[` display; `$`, `\(` inline. Paragraph-limited like `mathAt` in `latexCompletion.ts` (reuse by exporting `paragraphAround`).
- `mathPreview(labels: { off: string; hide: string }, onOff: () => void): Extension` — state field of the current range (null after Esc until the cursor leaves it), `showTooltip` above (`above: true`) at the range start, DOM: `div.cm-math-preview` with the KaTeX HTML (`katex.renderToString(latex, { displayMode, throwOnError: false, output: "html" })`; on a thrown error a `span.cm-math-preview-error` with the message) and a `button` `labels.off`. Esc runs only when the box is shown.
- `mathPreviewSetting.ts`: `MATH_PREVIEW_KEY = "paperz.mathPreview"`, `loadMathPreview(storage?)`, `setMathPreview(on)`, `useMathPreview(): { on: boolean; set(on: boolean): void }` (`useSyncExternalStore`, like `uiZoom.ts`).
- `LatexEditor`: a `Compartment` holding `mathPreview(...)` or `[]`, reconfigured from `useMathPreview().on`; read-only editors get it too.
- i18n: `write.preview.off` ("Tắt xem trước"/"Turn preview off"), `settings.editor` ("Trình soạn thảo"/"Editor"), `settings.mathPreview` ("Xem trước công thức khi con trỏ ở trong"/"Preview math at the cursor"), `settings.mathPreviewHint`.

- [ ] **Step 1:** Tests: `mathAtCursor("a $x^2$ b", 4)` → `{latex:"x^2",display:false}`; at 1 → null; `\begin{align}a&=b\\c\end{align}` inside → latex starts `\begin{aligned}`; `\[\frac{a` (unclosed) → null (no range). Editor test: cursor into `$x$` shows `.cm-math-preview`; Esc hides it; `setMathPreview(false)` removes it from an open editor; `$\frac{a}$` shows text, no throw. `EditorSection` test: checkbox reflects and sets the stored value.
- [ ] **Step 2:** Run: fails.
- [ ] **Step 3:** Implement. CSS: `.latex-editor .cm-tooltip.cm-math-preview` with `background: var(--paper); color: var(--ink); border: var(--edge); padding: 6px 10px; max-width: 40em; overflow-x: auto`; the button like other small text buttons (reuse an existing class if one fits); the error in `var(--muted)`.
- [ ] **Step 4:** `pnpm vitest run`, `pnpm lint`, `pnpm typecheck` all pass.
- [ ] **Step 5:** Commit `feat(ui): math preview at the cursor in the editor, with an off switch`.
