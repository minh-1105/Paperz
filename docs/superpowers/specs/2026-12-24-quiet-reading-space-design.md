# 0.1.3: a quieter reading space (design)

Date: 2026-12-24. Status: approved by the maintainer in conversation (2026-12-24); this document writes it down.
Source of the items: `update.md`, section "0.1.3 (in progress)", the **Interface** items (local file, never committed).

## Intent

The maintainer finds the interface too big and reading uncomfortable: the chrome around the PDF takes the room the pages should have. On a laptop with Windows display scaling at 125–150 % it is worse. 0.1.3 gives that room back, and fixes two smaller gaps they hit (a compile log that cannot be closed, a rename button they could not see), and adds an export of a translated project with its sources.

The PDF-layout work listed in the same `update.md` section (parser versions 10–11) already shipped inside the rebuilt 0.1.2 on 2026-12-23. 0.1.3 is this interface work.

## Goals

1. **One toolbar row above the PDF**, icons only, in read mode and in write mode, instead of today's stack of up to four rows.
2. **Compile log can be hidden** and shown again.
3. **Export a project as a `.zip`** with its sources and the translated PDF.
4. **Zoom the whole interface** (Ctrl + = / − / 0, and a Settings row), remembered between runs.
5. **A layout that adapts** when the app is narrow (small window or zoomed interface).
6. **Rename in the library that people can find**: a visible ⋯ button, plus double-click and F2.
7. **An experience review**: a ranked list of small fixes for the maintainer to choose from (a document, not code).

## Non-goals

- New features in the PDF view itself (search, thumbnails, annotations).
- Restyling `src/components/ui/` (affectUI items stay as published; theme via `--aui-*` tokens only).
- Swapping every existing icon for Iconoir. Only icons that the new toolbar and the library need are taken from Iconoir; others stay unless a toolbar set needs them to match.
- Interface languages beyond `vi`/`en`.

## Anti-goals (a failure even if it works)

- **Coupling the two PDF sides in a new way.** Each side keeps its own zoom. Changing one side's zoom must not move, scroll or zoom the other side (the maintainer reverted exactly such a side effect before). Linked scrolling stays as it is today.
- Status shown by colour. Black and white only; pressed and state marks by shape (filled vs outline, marks).
- A toolbar that wraps onto a second row.
- Hard-coded strings: every label, tooltip and `aria-label` goes through i18n (`vi`, `en`).
- Hiding something the user must act on: errors, "no TeX found", a failed compile stay visible in full.
- Network calls or a new service. The zip export is local only.

## Constraints

- Project rules in `agents.md`: Tauri commands are thin and call `paperz-core`/`paperz-pipeline`; library code has no `unwrap()`; `thiserror` in libraries; fmt, clippy, Rust tests, UI lint/typecheck/tests must pass.
- New dependency: `zip` (MIT; version 4.6.1 is already in `Cargo.lock` through `tauri-plugin-updater`). Use the same major version, default features off, only what is needed to write deflate archives. State the reason in the commit.
- Iconoir (MIT, © 2021 Luca Burgio): shapes copied into `PATHS` in `ui/src/shell/icons.tsx` from the regular set in `C:\PaperZ\resources\iconoir\icons\regular\` (local reference copy, not in git). Keep the MIT notice in `ui/src/shell/ICONOIR-LICENSE`, point to it from the header comment of `icons.tsx`, note the Iconoir name beside each copied `IconName`. Once the first Iconoir icon is in, add the Iconoir credit (link and licence) to `README.md` beside the other credits.
- Tooltips use `ui/src/components/ui/tooltip-clean.tsx` (already in the repo). The tooltip text is the button's name, plus its shortcut when there is one; the same name is the `aria-label`.
- No scripted clicking of the maintainer's app window to check UI details; check by unit tests and the maintainer's own use.

## Approaches (chosen in conversation)

**Folding the toolbar when narrow.**
- **A. CSS container queries (chosen).** Each button carries a fold priority; the toolbar is a size container; at fixed widths CSS hides the lowest-priority buttons and shows their entries in the ⋯ menu. No measuring in JS, no flicker on resize. Cost: the break widths are fixed numbers, tuned for the longer of the two languages.
- B. JS measuring with `ResizeObserver`. Exact for any label length, but more code and a possible one-frame jump on resize. Rejected.

**Zooming the interface.**
- **A. The webview's own zoom through Tauri (`Webview::set_zoom`) (chosen).** The device pixel ratio changes, so pdf.js renders the pages sharp, and CSS layout sees fewer CSS pixels, which drives the adaptive layout below.
- B. CSS `zoom` on the root. No Tauri call, but PDF canvases blur and pointer maths for Ctrl + wheel and dragging must be redone. Rejected.

**Export format.** **Zip (chosen)** over "a folder the user picks": one file to share is the common case.

**Zoom in side-by-side view.** **Keep a zoom per side (chosen)** over one shared zoom group acting on the last-used side: no change to behaviour the maintainer asked for.

## Design

### 1. The PDF toolbar (read and write modes)

Today, read mode side by side stacks: the top bar; `pane-tools` (`ui/src/read/PaperPdf.tsx`: "made at…", **Xuất lại**, **Mở project**); `pdf-bar` (`ui/src/write/PdfViews.tsx`: view choice, zoom, Liên kết, Ẩn nguồn); and a `pdf-side-head` per side (side name and its zoom). Write mode stacks: the compile row and the status line (`ui/src/write/PdfPane.tsx`), `pdf-bar`, and `CompileLog` under the PDF.

After: one row (`PdfToolbar`, new, shared by both modes) holds every control of that pane:

```
read:  [Gốc|Dịch|Song song] [⛓ linked] [⇔ hide source]  •status   … [↻ export again] [📂 open project] [⋯]
write: [▶ compile] [engine ▾] [⟳ auto]  [Gốc|Dịch|Song song] [⛓] [⇔]  •status  … [☰ log] [⬇ save ▾] [⋯]
```

- Every control is an icon button with tooltip and `aria-label`. The view choice may stay a segmented control of three icons (the existing `SegmentedControl`), each with a tooltip.
- Toggles (linked scrolling, hidden source, auto-compile, log shown) show their state by shape: filled icon or pressed outline vs plain outline. `aria-pressed` set.
- **Status mark:** "made at…", "compiling…" (spinner), "success in n s", "failed in n s", "timed out" become one small mark in the row (shape per state, e.g. spinner, filled dot, outlined cross), its full text in the tooltip and in a visually hidden `role="status"` text for screen readers. **Errors and notices that need an action stay in full** under the row as today: no TeX (with the Settings button), compile errors from `StatusLine`, save failures, `props.note`.
- **Side names and zoom when side by side:** the `pdf-side-head` row goes. Each side gets a small overlay in its top edge, over the pages: the name ("Bản gốc" / "Bản dịch") at the left, that side's zoom group (− n % +) at the right. The overlay fades while that side scrolls and returns when scrolling stops or the pointer is over it. When only one PDF is shown, its zoom group sits in the toolbar as today.
- **Folding:** the toolbar is a container (`container-type: inline-size`). Fold order, first to go: Open project, Export again, engine select, Auto-compile. Folded controls appear as rows in the ⋯ menu (name and icon); the ⋯ button shows only when something is folded. The view choice, compile, linked, save and log never fold. *Builder's call (not discussed):* when even those do not fit, the next to fold are, in order, the hide-source button, the zoom group and the status mark (its text is then in the ⋯ menu); and the split between panes is clamped so a PDF pane is never narrower than the never-fold controls plus ⋯ (about 280 px), in `ui/src/shell/layout.ts`. Break widths are the builder's to tune for the English and Vietnamese labels of the menu; the row must never wrap.
- **Save menu (write mode):** the save button opens a small menu with **PDF** (today's `export_project_pdf`) and **PDF + mã nguồn (.zip)** (section 3).
- Keyboard: every control reachable by Tab, Escape closes the ⋯ and save menus and returns focus to their button.

### 2. Hiding the compile log

- A toggle in the toolbar (☰, "Log") shows or hides `CompileLog`.
- The choice is remembered per app (not per project) in the same place the UI keeps its other view settings, and survives a restart.
- A compile whose result has **errors** opens the log even when it was hidden, without changing the remembered choice; the next successful compile follows the remembered choice again. Warnings alone do not open it.
- With no compile result yet the toggle is disabled.

### 3. Export as zip

- `paperz-core::projects` gets `export_zip(&self, id, dest: &Path) -> Result<(), ProjectError>`: writes, atomically (temp file then rename beside `dest`), a zip holding:
  - every file of the project tree as `Projects::tree` lists it (that already leaves out `.paperz/`), under a top folder named after the project (sanitised for file names);
  - the translated PDF (`.paperz/preview.pdf`) at the top of that folder as `<project name>.pdf`, if one exists (if not, the zip still holds the sources);
  - left out: LaTeX build leftovers in the tree (`*.aux`, `*.log`, `*.synctex.gz`, `*.fls`, `*.fdb_latexmk`, `*.out`, `*.toc`, `*.xdv`); every source file is kept, `.bib` included; `.bbl` is kept too, since arXiv sources often ship one without the `.bib`. A test checks that a `.bib` is in the zip.
  - The bundled fonts and their `OFL.txt` are already in the project's `fonts/` folder (written by `paperz-pipeline::tex::fonts`), so they come with the tree.
- Tauri command `export_project_zip(project_id, dest)`, a thin wrapper like `export_project_pdf`. The UI asks for the path with the same save dialog as **Lưu PDF**, default name `<project>.zip`.
- Tests against a temporary project: contents listed, `.paperz/` absent, build leftovers absent, PDF present under its name, unicode project names, a missing preview.

### 4. Interface zoom

- Steps: 80, 90, 100, 110, 125 %. Ctrl + = (and Ctrl + +) one step up, Ctrl + − one step down, Ctrl + 0 back to 100 %. A Settings row with the same steps (a select or segmented control).
- Applied with `Webview::set_zoom` through a Tauri command (or the JS webview API if the app already allows it); Tauri's own `zoomHotkeysEnabled` stays off so the keys are not handled twice.
- Stored in the app's settings with the other UI preferences; applied at start before the first paint if possible, else as soon as the window loads.
- Ctrl + wheel over a PDF stays the PDF's own zoom and never zooms the interface. Ctrl + wheel elsewhere does nothing new.
- The keys work in every screen, except that inside the LaTeX editor they must not break CodeMirror's own bindings (check that Ctrl + = / − / 0 are free there).
- Check that pdf.js renders sharp at the new device pixel ratio (it reads `devicePixelRatio`; a re-render on change may be needed).

### 5. Adaptive layout

Widths are the app's width in CSS pixels, so a zoomed interface and a small window behave the same.

- **Under ~1100 px:** the side panel (library, contents, files, glossary…) opens over the panes instead of pushing them, with a scrim-free edge shadow or outline; it closes after a pick and on Escape or a click outside.
- **Under ~900 px:** side by side shows one PDF at a time; the view choice in the toolbar switches between them (the "both" option is disabled with a tooltip saying why). The top bar drops its text labels and keeps icons with tooltips.
- **Other two-pane screens under ~900 px** (decided): write mode (editor beside the PDF, `WritePanes`) and the bilingual Reader (original beside translation) also show one pane. Which one follows the existing left/right choice of the Layout menu; when the app is wide again, the layout the user had chosen comes back (the narrow state is derived from the width, never written into `shell.layout`).
- **Reading column** (decided): only when one language is shown (layout left or right), the reader's text keeps a measure of about 75 characters and is centred, instead of growing with the window. Side by side ("both") stays as today: the sheet up to 1400 px and the split the user drags.
- **Window minimum width:** lowered from 900 to 720 px (`src-tauri/tauri.conf.json`).
- Toolbars fold into ⋯ as in section 1; nothing wraps onto a second row.

### 6. Rename in the library

- Cause found: the ⋯ button exists on every row (`ui/src/read/LibraryPanel.tsx`, `Editable`) but its icon is three dots of about 1.5 px, so it looks empty.
- Replace the `more` shape with Iconoir's `more-horiz` (filled dots); the row under the pointer or with keyboard focus, and the selected row, get the existing wash background so the button reads as part of the row.
- **Double-click on the name** opens the existing rename field in place; **F2** does the same for the row that has focus or is selected. Enter saves, Escape cancels (the existing field already does). Works for papers and projects.

### 7. Experience review (after 1–6)

A document at `docs/superpowers/specs/2026-12-xx-ux-review.md`: every screen (library, reader, PDF view, editor, Settings, Add paper, New project) at 100 % and at 125–150 % scaling, against `docs/superpowers/specs/2026-12-15-ui-design.md`: vertical room used by chrome, rows that could merge, labels that could be icons, notices that outstay their use, keyboard paths. Output: small fixes ranked by reading room given back, for the maintainer to pick. No code in this step. Screens are looked at from tests and code, plus at most one screenshot per screen if useful; no scripted clicking of the maintainer's window.

### 8. Release

When 1–6 are built and checked: version 0.1.3 in `Cargo.toml`, `src-tauri/tauri.conf.json`, `ui/package.json`; signed build and `xtask release-files` as in `update.md` "Making a release"; install for the maintainer's test. Push, GitHub release and `latest.json` only after the maintainer says the test is ok.

## Left to the builder

- Exact icons from Iconoir for each control (pick by name, render candidates to a PNG sheet in the scratchpad to look at them, never in the repo).
- Break widths for toolbar folding and the exact fade timing of the side overlays.
- Where the log choice and interface zoom are stored, following how existing UI preferences are kept.
- Component split (`PdfToolbar` and its parts) and CSS class names.
- Order of work, as long as each step leaves the app working and checks passing.
