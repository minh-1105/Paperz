# Workspace layout and LaTeX writing (version 1)

Status: draft, for the user's approval. Extends and partly replaces
`2026-12-15-ui-design.md` (the reader, its marks and the black-and-white rules stay; the shell
around them changes).

Reference prototype: `.superpowers/prototype/index.html` (git-ignored, synthetic data). The user
approved it as the UI of the first version on 2026-12-15 ("lấy UI này cho version đầu tiên").

## 1. Intent

PaperZ gets two modes in one Overleaf-style workspace:

- **Read & translate:** what exists today (library, bilingual reader, add paper) plus the
  remaining UI parts (translate, edit, glossary, set-aside translations, settings).
- **Write LaTeX:** create and edit `.tex` projects, compile them offline with the TeX already on
  the machine, see the PDF next to the source, and turn a translated paper into a LaTeX project
  (English, Vietnamese or bilingual) to edit and export as PDF.

Why: the user wants the translated paper to end up as a real, editable document, and wants to
write LaTeX without leaving the app or going online.

## 2. Goals, non-goals, anti-goals

Goals
- One workspace shell for both modes: top bar, icon rail, resizable side panel, two panes with a
  divider, layout menu. Every PaperZ function reachable from it.
- Write mode: file tree with collapsible folders, editor with LaTeX highlighting, compile, PDF
  preview, readable error list that jumps to the line, jump between source and PDF.
- Generate a LaTeX project from a paper.

Non-goals (v1)
- Real-time collaboration, track changes, comments, history, Git/Dropbox sync, template gallery,
  journal submission (Overleaf features the user does not need on a one-person local app).
- A WYSIWYG editor. The "Visual" toggle in the prototype is a read-only preview in v1 (§5.4).
- Edits in a generated project flowing back into the paper's translations.
- AI chat (declined in the UI spec). An AI "explain this compile error" can come later.

Anti-goals
- Any network use by the app for writing (fonts, packages, compile). MiKTeX may download
  missing packages on its own; that is MiKTeX's setting, not PaperZ's.
- Colour as status. Black and white only, status by shape.
- Paper text able to run commands: generated `.tex` must escape all paper text (§6.3).

## 3. Constraints

- `agents.md`: Tauri commands stay thin; logic in `paperz-core` / `paperz-pipeline`. Network only
  in `core::arxiv` and `llm`. Strings through i18n (`vi`, `en`). Generated types for Rust data.
  Ask before new dependencies.
- No Document schema change is needed (`SCHEMA_VERSION` stays 1); projects live beside the
  library, not in `document.json`.
- **Finding on the user's machine (2026-12-15):** MiKTeX 25 has `latexmk.exe`, `xelatex`,
  `pdflatex`, `lualatex`, `bibtex`, `biber` and `synctex`, but `latexmk` fails because there is
  no Perl. This is the MiKTeX default on Windows. So the compile cannot depend on `latexmk`
  alone (§5.3).
- Noto Serif is not installed as a system font on this machine, and XeLaTeX can only use fonts it
  can find. Generated Vietnamese projects carry their font (§6.2).

## 4. Approaches

### 4.1 How a translated paper becomes LaTeX

- **A. Generate a new `.tex` from the Document (chosen; approved by the user on 2026-12-15).**
  Simple `article` template: title, authors, abstract, sections, paragraphs, equations from their
  LaTeX, figures copied from `assets/`, tables, bibliography. Works for LaTeX and PDF imports.
  Loses the paper's original look.
- B. Put translations back into the original LaTeX source. Keeps the look, but `core::latex`
  records no source positions and expands macros before splitting blocks, so it needs a large
  parser change, and PDF imports cannot use it. Possible later.

### 4.2 Compile runner

- **Own runner (recommended).** PaperZ runs the engine itself: engine → `bibtex`/`biber` if the
  `.aux`/`.bcf` asks for it → engine again until the log stops asking to rerun (at most 4
  passes). Works on MiKTeX without Perl and on TeX Live. Same behaviour everywhere.
- Use `latexmk` when it works, own runner otherwise. Two code paths and two kinds of logs.
- Require `latexmk` (tell the user to install Perl). Fails on the user's own machine today.

### 4.3 Editor

- **CodeMirror 6 (recommended; needs dependency approval).** MIT. What Overleaf uses. LaTeX mode
  from `@codemirror/legacy-modes` (stex), search, undo, line numbers, folding, decorations for
  error lines. About 150 kB gzip.
- Monaco: heavy (several MB), no LaTeX mode built in.
- Hand-made textarea + overlay (the prototype's trick): no real undo history, search or folding;
  slow on long files.

## 5. Design

### 5.1 Shell (both modes)

As in the prototype:

- **Top bar** (drag region, no OS title bar): brand, side-panel toggle (Ctrl+B), title (paper or
  project), mode switch **Đọc & dịch / Viết LaTeX**, the mode's actions, **Bố cục** menu, round
  window buttons.
  - Read actions: draft/careful select, **Dịch mục này**, **Tạo bản LaTeX**.
  - Write actions: **Mã / Trực quan** toggle.
- **Rail** (48 px): Library, Table of contents (read) or Files (write), Search, Glossary (badge =
  pending terms), Set aside (read; badge = count), Settings at the bottom. Clicking the active
  icon closes the panel.
- **Side panel**: resizable 180–420 px by dragging its edge; width remembered.
- *Changed 2026-12-31* (`2026-12-31-topbar-panels-design.md`): the rail is gone; its buttons and
  Settings are in the top bar, and the side panel always lies over the panes.
- **Two panes and a divider** (28 px): drag the divider to change the split (20–80 %, remembered
  per mode). Read: ⇄ on the divider swaps original/translation (still remembered). Write: two
  arrows on the divider, source → PDF and PDF → source.
- **Layout menu**: both panes / left only / right only; side panel on/off.
- Add paper, Settings and New project open in the main area, replacing the panes (Esc closes),
  as the current Add paper does. No modals.
- The state of the shell (mode, open panel, widths, split, layout, open folders) is kept in
  `localStorage`.

Status shapes used everywhere: empty ring = not translated, half disc = partly, full disc =
done, dashed ring with `!` = needs review; filled square = compile error, outline triangle =
warning, ring = info; a dot = edited by you.

### 5.2 Read & translate

The reader keeps the approved design (aligned rows, one scrollbar, click to outline both sides,
KaTeX), now inside the two panes with the divider running full height. Then the remaining parts
of the UI spec, placed as in the prototype:

- **Translate section**: progress bar and "Đang dịch n/m" in the translation pane header; blocks
  waiting have a dotted outline; per-block events from
  `Pipeline::translate_section_with_progress`. Config errors (no model, no key) say what to do and
  link to Settings.
- **Edit**: double-click a block; placeholders are atoms (TipTap, already approved). Replacing a
  human translation asks first, inline under the block.
- **Glossary**: side panel list; approve / reject `pending` terms; "propose terms for this
  section" runs the Terminology agent.
- **Set aside**: side panel list from `library::outdated_translations`; use again / drop.
- **Search**: side panel over `core::search`.

### 5.3 Write LaTeX: projects and compile

**Where projects live:** `<data-dir>/projects/<project-id>/` with the user's files, plus
`<data-dir>/projects/<project-id>/.paperz/project.json` (name, created, source `doc_id` and
language if generated, main file, engine). Build output goes to `.paperz/build/`, so the user's
folder stays clean (`-output-directory`). The Library panel lists projects under the papers.

**Files:** create file/folder, rename, delete (asks first), upload (copy in), all through Tauri
commands that resolve every path inside the project folder and refuse anything outside it
(`..`, absolute paths, symlinks leaving the folder). Text files open in the editor; images and
PDFs open in the right pane.

**Compile** (§4.2, own runner):
- Find TeX once at start and on "Dò lại" in Settings: `PATH`, then
  `%LOCALAPPDATA%\Programs\MiKTeX\miktex\bin\x64`, `C:\Program Files\MiKTeX\miktex\bin\x64`,
  TeX Live's `C:\texlive\<year>\bin\windows`, and the usual Linux/macOS paths. Settings shows
  what was found. None found → the PDF pane says so and how to fix it.
- Engine per project (XeLaTeX default for Vietnamese, pdfLaTeX for English, LuaLaTeX available).
  Always `-interaction=nonstopmode -synctex=1 -output-directory=.paperz/build`, file:line
  errors and shell escape off. The flags differ by distribution: TeX Live
  `-file-line-error -no-shell-escape`, MiKTeX `-c-style-errors -disable-write18` (checked on
  MiKTeX 25 with `xelatex --help`).
- Timeout per run (Settings: 60 s default), the whole process tree killed on timeout or on a new
  compile. One compile per project at a time.
- Save before compile; Ctrl+Enter compiles; "auto compile" after typing stops (off by default).
- The log is parsed into a list: `file:line: message` errors, `LaTeX Warning`, undefined
  references/citations, overfull boxes (info). Clicking one opens the file at the line. The raw
  log stays readable below the list.

**PDF preview:** `pdfjs-dist` (already approved), pages rendered in the right pane, zoom,
download/save as. The last good PDF stays visible after a failed compile.

**Source ↔ PDF:** the `synctex` program from the TeX distribution (`synctex view` and
`synctex edit`), called by the app; no new dependency. If `synctex` is missing, the arrows are
hidden.

### 5.4 Write LaTeX: editor

CodeMirror 6 (pending approval): LaTeX highlighting in black and white (commands bold,
environments underlined, comments grey italic, math on a light grey ground; since 2026-12-31 a
colour per kind of token in every theme instead, see `2026-12-31-code-colours-design.md`), line numbers that
follow wrapped lines, search/replace, undo, bracket matching, folding of environments, error lines
marked with a hatched gutter. Outline of the open file (`\section`, `\subsection`) in the Files
panel. Save on Ctrl+S and when switching files; unsaved files are marked with a dot in the tree.

"Trực quan" in v1: a read-only preview of the open file (headings, paragraphs, commands shown
small). A real visual editor is later.

### 5.5 Generate a project from a paper (approach A)

"Tạo bản LaTeX" opens New project with: start from this paper / empty project / existing folder
or `.zip`; language Vietnamese / bilingual / English; project name. Generation is a function in
`paperz-core` next to the Markdown export (§6).

## 6. The generator (`core::export::latex`)

### 6.1 Output

`main.tex`, `figures/` (copied assets), `fonts/` (Vietnamese only), `.paperz/project.json`.
Bibliography as `thebibliography` with `\bibitem{<key>}` from `Document.references`, so no BibTeX
run is needed and PDF imports work the same way.

### 6.2 Template

`article`, 11pt, `amsmath`, `amssymb`, `graphicx`, `hyperref`, `booktabs`.
Vietnamese and bilingual: XeLaTeX with `fontspec`, `\setmainfont{NotoSerif}[Path=fonts/, ...]`
using Noto Serif TTF files copied into the project (OFL-1.1, shipped as an app resource), so the
project compiles on any machine with XeLaTeX. English: pdfLaTeX with Latin Modern.

### 6.3 Blocks

- Paragraph: translation (or original for English; both for bilingual, the translation under the
  original). Text is **escaped** (`\ { } $ & # ^ _ % ~`), then placeholders are restored from
  their stored `value` (math, `\cite`, `\ref`, URLs, inline code). Paper text is untrusted: only
  placeholder values, which came from the paper's own LaTeX, are written raw.
- Untranslated block in a Vietnamese project: the English text, preceded by `% CHƯA DỊCH`.
  `needs_review`: preceded by `% CẦN XEM LẠI`.
- Equation: its `latex` in `equation*` (or `\[ \]`); PDF imports whose equations are pictures use
  `\includegraphics`.
- Figure: `\includegraphics` of the copied asset (PDF/PNG/JPG), caption translated.
- Table: Markdown converted to `tabular` with `booktabs`; caption translated.
- Code: `verbatim`.
- Headings: translated heading units (`<section_id>.h`).

With shell escape off, generated text cannot run programs. A paper's equation may still
`\input` a local file; the output is only the user's own PDF, so this is accepted.

## 7. Where the code goes

| Part | Place |
|---|---|
| Projects (create, list, file ops with path guard, `project.json`) | `crates/core/src/writing/project.rs` |
| TeX discovery, compile runner, timeout, log parser, bundled fonts | `crates/pipeline/src/tex/{discover,args,compile,log,fonts}.rs` (built). In `paperz-pipeline`, not `core`, because `process-wrap` (kills the process tree) needs Rust 1.88. Local processes only, no network. One timeout covers the whole compile |
| SyncTeX calls | `crates/core/src/writing/synctex.rs` |
| LaTeX generator | `crates/core/src/export/latex.rs` (beside the Markdown export) |
| Tauri commands | `src-tauri/src/commands/writing.rs`, thin |
| View types for the UI | `Api` in `xtask`, then `gen-schema` and `pnpm gen-types` |
| UI | `ui/src/shell/` (top bar, rail, panel, panes, layout menu), `ui/src/read/`, `ui/src/write/` |

Tests: path guard (`..`, absolute, symlink), log parser on recorded logs from MiKTeX and TeX Live
(fixtures, no TeX needed in unit tests), generator snapshots (insta) for a LaTeX and a PDF import
in each language, escaping of every special character. One `#[ignore]` test compiles a generated
project with the real TeX. CI may install TeX Live later; not required for v1.

Docs: `architecture.md` §1 and §13 (writing moves into this phase), a new section for writing;
`agents.md` repo map; the UI spec points here for the shell.

## 8. Order of work

Each step runnable; ask before each commit.

1. Shell: top bar with mode switch and layout menu, rail, resizable panel, panes with divider,
   `localStorage`. Move today's library, table of contents, reader and Add paper into it. Done.
2. Translate section (old part 4). Done.
3. Edit translations, set-aside panel (old part 5). Done.
4. Glossary panel and search panel (old part 6). Done.
5. Settings, including TeX discovery (old part 7). Done.
6. Projects and file tree, CodeMirror editor, save. Done.
7. Compile runner, log list, PDF preview (pdf.js). Done.
8. Generator and New project from a paper. Done.
9. SyncTeX arrows; read-only "Trực quan". Done.
10. PDF figures in the reader with pdf.js (old part 8). Done.

Then the trials with real connections, as already agreed.

## 9. New dependencies

- `@codemirror/state`, `@codemirror/view`, `@codemirror/commands`, `@codemirror/language`,
  `@codemirror/search`, `@codemirror/legacy-modes` (all MIT). Approved by the user on 2026-12-15.
- Noto Serif TTF files for generated projects (OFL-1.1): done, embedded in `paperz_pipeline::tex::fonts`.
- Rust: `process-wrap` 11.1 in `paperz-pipeline` (Apache-2.0 OR MIT, already in the tree via
  `rmcp`), to kill a compile's process tree: done.

## 10. Calls made by the builder (Claude), open to correction

- Own compile runner instead of `latexmk` (§4.2), because `latexmk` fails on the user's machine.
- Projects under `<data-dir>/projects/`, build output in `.paperz/build/`.
- `thebibliography` instead of BibTeX for generated projects.
- Fonts copied into each Vietnamese project.
- "Trực quan" is read-only in v1.
- Shell state in `localStorage`, not in the DB.
- No modals; full-area views for Add paper, Settings, New project.
- Order of work in §8 (UI parts first, writing after).

## 11. Left to the builder

Exact spacing and sizes (follow the prototype), icon drawings (one stroke weight, authored SVG),
log parser details, how many compile passes before giving up (≤ 4), debounce time for auto compile,
the exact list of TeX search paths per OS.
