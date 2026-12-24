# Quiet reading space (0.1.3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the PDF pages their room back (one icon toolbar, hideable log), add a zip export, interface zoom, an adaptive layout and findable rename, then build 0.1.3 for the maintainer's test.

**Architecture:** UI work in `ui/src` (React, CSS container queries, `localStorage` preferences like `paperz.shell`), one new core function `Projects::export_zip` with a thin Tauri command, and the webview zoom through `@tauri-apps/api/webview`. No schema change, no prompt change.

**Tech Stack:** Rust (paperz-core, src-tauri, `zip` crate), React 19 + TypeScript + Vitest, Tauri 2.

**Spec:** `docs/superpowers/specs/2026-12-24-quiet-reading-space-design.md`

## Global Constraints

- Black and white only; state by shape (filled vs outline, `aria-pressed`), never colour.
- Every user-visible string in `ui/src/locales/vi.json` and `en.json`; tooltip text = `aria-label` = the control's name; shortcut in the tooltip's `shortcut` prop.
- Tooltips: `ui/src/components/ui/tooltip-clean.tsx`; do not edit files in `ui/src/components/ui/`.
- Icons: Iconoir regular set, copied as shapes into `PATHS` of `ui/src/shell/icons.tsx`, Iconoir name in a comment; MIT notice in `ui/src/shell/ICONOIR-LICENSE`.
- Each PDF side keeps its own zoom; changing one side must not zoom, scroll or move the other. Linked scrolling unchanged.
- Toolbar never wraps; errors, "no TeX", save failures and `note` stay visible in full.
- No network; no new service. New dependency only `zip` (MIT), same major as `Cargo.lock` (4.x), `default-features = false`.
- Library code: no `unwrap()`/`expect()` without a comment; `thiserror`; Tauri commands thin.
- Before each commit: the checks of the parts touched (`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p <crate>`; `cd ui && pnpm lint && pnpm typecheck && pnpm test`). LF line endings. Conventional Commits, no attribution lines. Commit on `feat/quiet-reading`; no push.
- No scripted clicking of the maintainer's app window.

## Review Focus

1. Ctrl + − / = / 0 pressed while typing in an input or the LaTeX editor: zooms the interface, inserts nothing, and CodeMirror keeps `Mod-s` / `Mod-Enter` (test in Task 7).
2. Window shrunk under 900 px and widened again: the layout chosen before (`both`) comes back; picking a side while narrow never writes `shell.layout` (test in Task 8).
3. A project name with `: ? * / \ "` or only spaces: the zip's top folder is still a valid name (test in Task 1).
4. Log hidden, compile with errors (opens), user hides it, next compile succeeds (stays hidden), next errors (opens again) (test in Task 6).
5. Zooming the original side in side-by-side view leaves the translated side's zoom and scroll as they were (test in Task 5).

---

### Task 1: Export a project as zip (core, Tauri, UI api)

**Files:**
- Modify: `Cargo.toml` (workspace deps: `zip`), `crates/core/Cargo.toml`, `crates/core/src/projects.rs`
- Modify: `src-tauri/src/commands.rs` (after `export_project_pdf`, ~line 1145), `src-tauri/src/main.rs:164`
- Modify: `ui/src/api/commands.ts` (after `pickSavePdf`)
- Modify: `architecture.md:314` (add `export_project_zip`)
- Test: `crates/core/tests/projects.rs`

**Interfaces:**
- Produces: `Projects::export_zip(&self, id: &str, dest: &Path) -> Result<(), ProjectError>`; new variant `ProjectError::Zip(String)` (`#[error("zip: {0}")]`); Tauri `export_project_zip(project_id: String, dest: String) -> Result<(), String>` (errors through `project_error`); TS `exportProjectZip(projectId: string, dest: string): Promise<void>` and `pickSaveZip(name: string): Promise<string | null>` (filter `{ name: "ZIP", extensions: ["zip"] }`).

- [ ] **Step 1: Add `zip`.** Workspace: `zip = { version = "4.6", default-features = false, features = [<deflate feature of 4.6 that uses flate2/zlib-rs already in Cargo.lock>] }`; `crates/core`: `zip.workspace = true`. Run `cargo tree -p paperz-core -e normal -i zip` and check that no crate new to `Cargo.lock` came in besides features (`git diff Cargo.lock`).
- [ ] **Step 2: Write failing tests** in `crates/core/tests/projects.rs`, each on a temp project with `main.tex`, `refs.bib`, `paper.bbl`, `fig/a.png`, `fonts/OFL.txt`, `main.aux`, `main.log`, `main.synctex.gz`, `sub/x.toc` and a `.paperz/preview.pdf`:
  - `export_zip_lists_sources_and_pdf`: names are exactly `{name}/main.tex`, `{name}/refs.bib`, `{name}/paper.bbl`, `{name}/fig/a.png`, `{name}/fonts/OFL.txt`, `{name}/{name}.pdf` (order free), and `{name}/{name}.pdf` bytes equal the preview.
  - `export_zip_leaves_out_build_files_and_app_dir`: no entry ends in `.aux`, `.log`, `.synctex.gz`, `.toc`, none contains `.paperz`.
  - `export_zip_without_preview_has_sources`: no preview → Ok, no `.pdf` entry.
  - `export_zip_names_folder_safely`: project named `a: b?*/"c` → top folder `a_ b___c` style (every Windows-forbidden char `<>:"/\|?*` → `_`, trimmed of spaces and dots); a name of only spaces → `project`; unicode `Bài báo` kept.
  - `export_zip_unknown_project_fails`: `NotFound` or `InvalidId`.
  - `export_zip_replaces_existing_dest`: writing twice to the same `dest` succeeds and the result opens.
  Read entries back with `zip::ZipArchive`.
- [ ] **Step 3: Run** `cargo test -p paperz-core --test projects export_zip` → FAIL (no method).
- [ ] **Step 4: Implement `export_zip`.** Walk with `self.tree(id)` (already skips `.paperz/`), files only; skip suffixes `.aux .log .synctex.gz .fls .fdb_latexmk .out .toc .xdv` (ASCII case-insensitive); entry names `{folder}/{path}` with `/`; deflate; then the preview as `{folder}/{folder}.pdf` if `PREVIEW_FILE` exists. Write to a temp file beside `dest` (`dest` with `.part` added), then `fs::rename` over `dest` (remove `dest` first on Windows if rename fails because it exists). `fn zip_folder_name(name: &str) -> String` private helper for the rules in the test. Map `zip::result::ZipError` to `ProjectError::Zip(e.to_string())`.
- [ ] **Step 5: Run** the tests → PASS.
- [ ] **Step 6: Tauri + TS.** Add the command (same shape as `export_project_pdf`), register it in `main.rs`, add the two TS functions, add `export_project_zip` to `architecture.md:314` beside `export_project_pdf`.
- [ ] **Step 7: Checks** fmt, clippy, `cargo test -p paperz-core -p paperz-desktop` (the src-tauri package name as in its Cargo.toml), `pnpm typecheck`.
- [ ] **Step 8: Commit** `feat(core): export a LaTeX project as a zip with its sources and PDF` (body: reason for `zip`: already in the lock through the updater, MIT).

### Task 2: Iconoir icons

**Files:**
- Modify: `ui/src/shell/icons.tsx`
- Create: `ui/src/shell/ICONOIR-LICENSE` (full MIT text, © 2021 Luca Burgio, from `C:\PaperZ\resources\iconoir\LICENSE`)
- Modify: `README.md:179` (credit: Iconoir, https://github.com/iconoir-icons/iconoir, MIT)
- Test: `ui/src/shell/icons.test.tsx` (create)

**Interfaces:**
- Produces new `IconName`s (Iconoir name in brackets; implementer may swap one after rendering candidates to a PNG sheet in the scratchpad): `more` replaced by [more-horiz], `original` [page], `translated` [translate], `sideBySide` [view-columns-2], `link` [link], `hideSource` [sidebar-collapse], `showSource` [sidebar-expand], `exportAgain` [refresh-double], `openProject` [open-new-window], `log` [terminal], `auto` [flash], `fitWidth` [arrow-separate], `zip` [archive], `statusOk` [check-circle], `statusFailed` [xmark-circle], `statusTimedOut` [clock], `statusInfo` [info-circle].
- `Icon` gains `filled?: boolean` (adds class `icon filled`; CSS fills closed shapes with `currentColor` for pressed toggles).

- [ ] **Step 1: Failing test** `icons.test.tsx`: renders every new name and asserts the `<svg>` has at least one child; `filled` adds class `filled`.
- [ ] **Step 2: Run** `pnpm test icons` → FAIL.
- [ ] **Step 3: Copy shapes.** Paths from the SVGs (drop `stroke-width="1.5"`, colour attributes; keep `fill="currentColor"` where Iconoir has it, e.g. the dots of more-horiz). Header comment: shapes from Iconoir, MIT, see `ICONOIR-LICENSE`. Add `.icon.filled path, .icon.filled circle { fill: currentColor }` only for shapes that close (document in a comment which).
- [ ] **Step 4: Run** tests → PASS; `pnpm lint && pnpm typecheck`.
- [ ] **Step 5: README credit** in the third-party sentence of line 179.
- [ ] **Step 6: Commit** `feat(ui): take toolbar icons from Iconoir`.

### Task 3: Rename that can be found

**Files:**
- Modify: `ui/src/read/LibraryPanel.tsx` (`Editable`, ~142-293), `ui/src/styles.css` (`.side-row`, ~211)
- Test: `ui/src/read/LibraryPanel.test.tsx`

**Interfaces:** Consumes `more` icon (Task 2). No new exports.

- [ ] **Step 1: Failing tests:**
  - `double-clicking a paper's name opens rename`: `dblClick` on the row's name → a textbox with the title as value.
  - `F2 on a focused project row opens rename`: focus the project's button, `keyDown F2` → textbox with the name; Enter calls `onRenameProject(id, newName)`.
  - `F2 while renaming does nothing new`: second F2 keeps the field and its edited text.
- [ ] **Step 2: Run** `pnpm test LibraryPanel` → FAIL.
- [ ] **Step 3: Implement.** On the `.side-row` div: `onDoubleClick` → `show("rename")` and reset `text` to `name`; `onKeyDown` with `e.key === "F2"` and `open !== "rename"` → same. CSS: `.side-row:hover`, `.side-row:focus-within` and a row whose item has `.on` get `background: var(--wash)` (the item keeps its own `.on` weight); the ⋯ button keeps its tooltip `sidebar.moreShort`, and add the hint "F2" via `title` → use `Tooltip` with `shortcut="F2"`.
- [ ] **Step 4: Run** → PASS; lint, typecheck.
- [ ] **Step 5: Commit** `fix(ui): show the library's more button, and rename with a double-click or F2`.

### Task 4: `PdfToolbar` (one row, folding, ⋯ menu, status mark)

**Files:**
- Create: `ui/src/write/PdfToolbar.tsx`, `ui/src/write/PdfToolbar.test.tsx`
- Modify: `ui/src/styles.css` (new section "PDF toolbar"), locales (`toolbar.more`, `toolbar.menu`)

**Interfaces:**
- Produces:
  ```ts
  export interface ToolButton {
    id: string;
    icon: IconName;
    label: string;            // tooltip + aria-label
    onClick: () => void;
    pressed?: boolean;        // toggle: aria-pressed, filled icon
    disabled?: boolean;
    shortcut?: string;
    /** 1 folds first. Left out: never folds. */
    fold?: 1 | 2 | 3 | 4 | 5 | 6 | 7;
  }
  export interface ToolStatus { kind: "running" | "ok" | "failed" | "timedOut" | "info"; text: string }
  export function PdfToolbar(props: {
    label: string;                 // aria-label of the role="toolbar"
    start?: ReactNode;             // never folds (view choice, compile…)
    buttons: ToolButton[];         // in row order
    /** Controls that are not buttons but fold (engine select): rendered in the row and, folded, in the menu. */
    extras?: { id: string; fold: ToolButton["fold"]; node: ReactNode }[];
    status?: ToolStatus;           // folds at 7
    end?: ReactNode;               // never folds (save menu)
  }): JSX.Element
  export function StatusMark(props: { status: ToolStatus }): JSX.Element
  ```
- Folding: root `.pdf-toolbar { container: pdftools / inline-size }`; each foldable child and its menu row carry `data-fold="n"`; container queries (widths tuned to the longer language, starting points 560/500/440/400/360/320/280 px for folds 1–7) hide row items `[data-fold="n"]` and show menu rows `.fold-menu [data-fold="n"]` (hidden by default). The ⋯ button (`toolbar.more`) is hidden until the first container query.
- Menu: button `aria-haspopup="menu"`, `aria-expanded`; list `role="menu"` with `role="menuitem"` rows (icon + label; `aria-checked` + `role="menuitemcheckbox"` for toggles); closes on pick and with `useDismiss` (Escape returns focus to ⋯).
- Status: `StatusMark` = icon (`Spinner` for running, `statusOk`, `statusFailed`, `statusTimedOut`, `statusInfo`) in a `Tooltip` with `text`, plus a visually hidden `<span role="status">{text}</span>`.

- [ ] **Step 1: Failing tests** in `PdfToolbar.test.tsx`:
  - `every button has its name as label and tooltip`: `getByRole("button", { name: "Liên kết" })`; hover shows tooltip text.
  - `a toggle shows its state`: `pressed` → `aria-pressed="true"` and the svg has class `filled`.
  - `foldable buttons also have a menu row`: with `fold: 1` the menu (after clicking ⋯) has `menuitem` "Mở project", and clicking it calls `onClick` and closes the menu.
  - `Escape closes the menu and returns focus`: focus on ⋯ after Escape.
  - `status is announced`: `getByRole("status")` has the text; the mark has no visible text.
  - `start and end never get data-fold`.
- [ ] **Step 2: Run** `pnpm test PdfToolbar` → FAIL.
- [ ] **Step 3: Implement** component + CSS (row height 36 px, `.ibtn` buttons, gap 2 px, `flex-wrap: nowrap; overflow: hidden`, spacer before `status`/`end`).
- [ ] **Step 4: Run** → PASS; lint, typecheck.
- [ ] **Step 5: Commit** `feat(ui): a one-row icon toolbar for PDFs that folds into a menu`.

### Task 5: Use the toolbar in the PDF views (read and write)

**Files:**
- Modify: `ui/src/write/PdfViews.tsx`, `ui/src/write/PdfView.tsx` (`PdfView`, `ZoomBar`), `ui/src/read/PaperPdf.tsx`, `ui/src/write/PdfPane.tsx`, `ui/src/styles.css` (`.pane-tools`, `.pdf-bar`, `.pdf-side-head` → removed or reused; new `.pdf-side-over`), locales
- Test: `ui/src/write/PdfViews.test.tsx` (create if missing), `ui/src/write/PdfPane.test.tsx`, `ui/src/read/PaperPdf` tests via `App.test.tsx` if that is where they are

**Interfaces:**
- Consumes: `PdfToolbar`, `ToolButton`, `ToolStatus` (Task 4); icons (Task 2).
- Produces: `PdfViews` and `PdfView` take `tools?: { start?: ReactNode; buttons?: ToolButton[]; extras?: …; status?: ToolStatus; end?: ReactNode }` and render the one `PdfToolbar` themselves, inserting their own controls: the view choice (`SegmentedControl` with icon options `original`/`translated`/`sideBySide`, labels as tooltips/`aria-label`) right after `start`; `link` toggle (never folds); hide/show source (`fold: 5`); zoom group when one PDF shows (`fold: 6`, as an `extras` node). `ZoomBar` gets `compact?: boolean` (icons only: −, value, +, `fitWidth` icon button with tooltip `compile.fitWidth`).
- Side overlay: in "both", each `.pdf-side` gets `<div className="pdf-side-over">` with the side name (small label) and `<ZoomBar compact …>` of that side; class `scrolling` while its pages scroll (set on scroll, cleared 600 ms after the last scroll event) → `opacity: 0.15`, back to 1 on `:hover`/`:focus-within`.
- `PaperPdf`: `start` empty; status = `{ kind: "info", text: status ?? t("compare.made", { time }) }`; buttons `exportAgain` (`fold: 2`, `compare.again`) and `openProject` (`fold: 1`, `compare.openProject`).
- `PdfPane`: `start` = compile button (`play`, `compile.compile`, shortcut `Ctrl+Enter`); `extras` = engine select (`fold: 3`); buttons = `auto` toggle (`fold: 4`), `log` toggle (Task 6 fills it; until then omit); `end` = save button (Task 6 turns it into a menu). `StatusLine` keeps rendering only `noTex` and `run.status === "error"` notices in full under the row; `running` / `done` become `status` (`running` → `compile.compiling`; `success` → `ok`; `timed_out` → `timedOut`; `failed` → `failed`, text plus `compile.keptPdf` when a PDF is kept).
- The `viewing` branch (a project file) keeps its back button as `start` of a toolbar with `PdfView`'s own zoom.

- [ ] **Step 1: Failing tests:**
  - `PdfViews`: `one toolbar row`: only one `role="toolbar"` named `compare.view…` toolbar label in the pane (zoom groups are not separate toolbars any more: make `ZoomBar compact` a `role="group"`).
  - `PdfViews`: `side names sit over the pages`: in "both", `getByText("Bản gốc")` is inside `.pdf-side-over`, no `h3`.
  - `PdfViews`: `zooming one side leaves the other` (Review Focus 5): click "zoom in" in the original's overlay → its value 110 %, translated still shows its old value; a spy `goTo` on the right handle not called.
  - `PdfPane`: `success is a mark with its text in the tooltip`: after a successful compile, `getByRole("status")` has `compile.success` text and no `.compile-status` paragraph.
  - `PdfPane`: `no TeX stays a full notice`: `role="alert"` with `compile.noTex` and the Settings button.
  - `PaperPdf`: `made at is a status mark`; `open project` reachable as a button or menu item.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement** as in Interfaces; delete `.pane-tools`/`.pdf-bar`/`.pdf-side-head` CSS no longer used; keep `.notice` styles.
- [ ] **Step 4: Run** all UI tests (other tests that looked for the old texts may need their queries moved to the new labels; keep their intent).
- [ ] **Step 5: Lint, typecheck; commit** `feat(ui): one toolbar row above the PDF, side names and zoom over each side`.

### Task 6: Compile log toggle and the save menu

**Files:**
- Create: `ui/src/write/logShown.ts`, `ui/src/write/logShown.test.ts`
- Modify: `ui/src/write/PdfPane.tsx`, `ui/src/App.tsx` (`PDF_PANE_API.saveZip`), locales (`compile.log` toggle label exists? add `compile.showLog`, `compile.hideLog`, `compile.savePdf`, `compile.saveZip`, `compile.saveMenu`)
- Test: `ui/src/write/PdfPane.test.tsx`

**Interfaces:**
- Produces: `LOG_KEY = "paperz.compileLog"`; `loadLogShown(storage?: Storage): boolean` (default `true`); `saveLogShown(on: boolean, storage?: Storage): void`; `useLogShown(result: ProjectCompile | null): { shown: boolean; toggle: () => void }` — on each new `result`: errors > 0 → shown `true` (storage untouched), else shown = stored value; `toggle` flips shown and stores it.
- `PdfPaneApi` gains `saveZip: (projectId: string, name: string) => Promise<boolean>` (App: `pickSaveZip(name)` then `exportProjectZip`). Default names: `${project.name}.pdf` / `${project.name}.zip` (was `${project.id}.pdf`).
- Save menu: `end` = a button (`download`, `compile.saveMenu`) opening a `role="menu"` with `compile.savePdf` (disabled without a PDF) and `compile.saveZip` (always enabled); failures show the existing `compile.saveFailed` notice.

- [ ] **Step 1: Failing tests** `logShown.test.ts` (Review Focus 4): stored false + result with an error → shown true, storage still `"0"`; toggle → false, storage `"0"`; next result success → false; next error → true; no result → toggle disabled in `PdfPane`. `PdfPane.test.tsx`: `save menu offers PDF and zip`: choosing zip calls `api.saveZip(id, "<name>.zip")`; log toggle button `aria-pressed` follows shown, and `CompileLog` region disappears when hidden.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS; lint, typecheck.
- [ ] **Step 5: Commit** `feat(ui): hide the compile log, and save a project as PDF or as zip with its sources`.

### Task 7: Interface zoom

**Files:**
- Create: `ui/src/shell/uiZoom.ts`, `ui/src/shell/uiZoom.test.ts`, `ui/src/settings/ZoomSection.tsx`, `ui/src/settings/ZoomSection.test.tsx`
- Modify: `ui/src/main.tsx` (apply before render), `ui/src/App.tsx` (keys; `<ZoomSection />` beside `<LanguageSection />`), `src-tauri/capabilities/default.json` (`"core:webview:allow-set-webview-zoom"`), `ui/src/write/PdfView.tsx` (`PageCanvas` re-renders on ratio change), locales (`settings.zoom`, `settings.zoomHint`, `shell.zoomIn`, `shell.zoomOut`, `shell.zoomReset`)

**Interfaces:**
- Produces: `ZOOM_STEPS = [0.8, 0.9, 1, 1.1, 1.25] as const`; `UI_ZOOM_KEY = "paperz.uiZoom"`; `loadUiZoom(storage?): number` (a step, default 1, bad values → 1); `saveUiZoom(z, storage?)`; `stepUiZoom(z: number, dir: 1 | -1): number` (clamped at the ends); `zoomKey(e: KeyboardEvent): 1 | -1 | 0 | null` (Ctrl/⌘ with `=`, `+`, `NumpadAdd` → 1; `-`, `NumpadSubtract` → -1; `0`, `Numpad0` → 0; anything else or with Alt → null); `applyUiZoom(z: number): Promise<void>` (`getCurrentWebview().setZoom(z)`, errors logged to console, ignored outside Tauri); `useUiZoom(): { zoom: number; set: (z: number) => void }` (one shared store so Settings and keys agree; `set` applies + saves).
- `useDevicePixelRatio(): number` in `PdfView.tsx` (a `matchMedia(\`(resolution: ${dpr}dppx)\`)` change listener re-subscribed on change); `PageCanvas`'s render effect depends on it.
- Keys: one `keydown` listener on `window` in capture phase in App; on a non-null `zoomKey` → `preventDefault()`, `stopPropagation()`, set zoom (0 → 1). Works in inputs and CodeMirror.

- [ ] **Step 1: Failing tests** `uiZoom.test.ts`: steps clamp (`stepUiZoom(1.25, 1) === 1.25`, `stepUiZoom(0.8, -1) === 0.8`, `stepUiZoom(1, 1) === 1.1`); `loadUiZoom` with `"1.1"` → 1.1, `"7"` → 1, garbage → 1; `zoomKey` table (Ctrl+`=`, Ctrl+`+`, Ctrl+`-`, Ctrl+`0`, `NumpadAdd`, plain `-` → null, Ctrl+Alt+`-` → null). `ZoomSection.test.tsx`: select shows 100 %, choosing 125 % calls the mocked `applyUiZoom(1.25)` and stores `"1.25"`. `App.test.tsx` (Review Focus 1): Ctrl+`-` fired on a focused `<textarea>`/editor element → zoom 0.9 applied, `defaultPrevented` true.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement**; mock `@tauri-apps/api/webview` in tests the way other Tauri modules are mocked in `testSetup.ts`.
- [ ] **Step 4: Check** `tauri.conf.json` has no `zoomHotkeysEnabled: true` (it must stay off); `cargo build -p <src-tauri package>` accepts the capability.
- [ ] **Step 5: Run** UI tests, lint, typecheck → PASS.
- [ ] **Step 6: Commit** `feat(ui): zoom the whole interface with Ctrl and = / - / 0, or in Settings`.

### Task 8: Adaptive layout

**Files:**
- Modify: `ui/src/shell/layout.ts` (+ `layout.test.ts`), `ui/src/App.tsx`, `ui/src/shell/SidePanel.tsx`, `ui/src/shell/LayoutMenu.tsx` (+ test), `ui/src/shell/TopBar.tsx`, `ui/src/Reader.tsx`, `ui/src/write/WritePanes.tsx`, `ui/src/styles.css`, `src-tauri/tauri.conf.json` (`minWidth: 720`), locales (`shell.bothTooNarrow`)
- Create: `ui/src/shell/useAppWidth.ts`

**Interfaces:**
- Produces in `layout.ts`: `export type Fit = "wide" | "medium" | "narrow"`; `fitFor(width: number): Fit` (`< 900` narrow, `< 1100` medium, else wide); `shownLayout(chosen: Layout, fit: Fit, narrowPick: "left" | "right" | null, mode: Mode, side: Side): Layout` — not narrow → `chosen`; narrow and `chosen !== "both"` → `narrowPick ?? chosen`; narrow and `both` → `narrowPick ?? (mode === "read" ? <the pane holding the translation, from side> : "left")`. `PDF_PANE_MIN = 280` and `clampSplitFor(pct: number, boxWidth: number, mode: Mode): number` (in write mode keeps the right pane ≥ `PDF_PANE_MIN` px when the box allows it, else `clampSplit`).
- `useAppWidth(): number` (`window.innerWidth`, updated on `resize`).
- App: `narrowPick` state (not stored), reset to `null` when fit leaves narrow; `onLayout` in narrow → sets `narrowPick` (for `left`/`right`), `both` disabled in `LayoutMenu` with tooltip `shell.bothTooNarrow`; everything that read `shell.layout` for display (`WritePanes`, `Reader`, `PaperPdf` view, `PdfPane wide`) uses `shownLayout(...)`. PDF view choice "both" in `PdfViews` disabled when narrow.
- Side panel `medium`/`narrow`: `SidePanel` gets `overlay?: boolean` → class `side overlay` (absolute over `.reader`, `box-shadow` outline, no `side-edge` push) and `onClose`; closes on Escape / pointer down outside (`useDismiss`), and App closes it after `openPaper`, a section pick, `openProject`, a file open, `openHit`.
- Top bar narrow: `.app.narrow .tbtn-label, .app.narrow .mode-label { display: none }` (the buttons keep `title`/tooltips).
- Reader: when `layout !== "both"` the `.sheet` gets class `single` → `max-width: calc(75ch + 28px + 40px)`.

- [ ] **Step 1: Failing tests** `layout.test.ts`: `fitFor(899) === "narrow"`, `fitFor(900) === "medium"`, `fitFor(1100) === "wide"`; `shownLayout("both","narrow",null,"read","right") === "right"` (translation on the right), `…("both","narrow","left",…) === "left"`, `…("both","wide","left",…) === "both"`; `clampSplitFor(80, 1000, "write")` ≤ 72; (Review Focus 2) `App.test.tsx`: set `innerWidth` 800 + `resize`, pick "left" in the Layout menu, set 1300 + `resize` → layout both again and `localStorage["paperz.shell"]` still has `"layout":"both"`. `LayoutMenu.test.tsx`: `both` disabled when `narrow`. Side panel: at 1000 px, picking a paper closes the panel; Escape closes it.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** all UI tests, lint, typecheck → PASS; `cargo build -p <src-tauri package>` for the config change.
- [ ] **Step 5: Commit** `feat(ui): adapt the layout to narrow windows and a zoomed interface`.

### Task 9: Experience review document

**Files:** Create `docs/superpowers/specs/2026-12-24-ux-review.md`.

- [ ] **Step 1:** For each screen (library, reader text, reader PDF, editor, Settings, Add paper, New project), from the components and CSS: rows of chrome and their heights at 100 % and as CSS px at 125 %/150 % (window 1280 × 820 → 1024 × 656 / 853 × 547 CSS px), rows that could merge, labels that could be icons, notices that outstay their use, keyboard paths (Escape, focus, shortcuts in tooltips), checked against `docs/superpowers/specs/2026-12-15-ui-design.md`.
- [ ] **Step 2:** A ranked table: fix, screen, reading room given back (px), size (S/M/L). No code.
- [ ] **Step 3: Commit** `docs: a review of the interface for small fixes`.

### Task 10: Build 0.1.3 for the maintainer's test

**Files:** `Cargo.toml`, `src-tauri/tauri.conf.json`, `ui/package.json` (version `0.1.3`), `Cargo.lock`; notes in the scratchpad (not in the repo); `update.md` (local, never committed).

- [ ] **Step 1:** Bump the three versions; `cargo check --workspace` updates `Cargo.lock`. Commit `chore: release 0.1.3` on the branch.
- [ ] **Step 2:** All checks of `agents.md`: `cargo fmt --all --check`, clippy `-D warnings`, `cargo test --workspace`, `cd ui && pnpm lint && pnpm typecheck && pnpm test && pnpm gen-types:check`, `cargo run -p xtask -- gen-schema --check`, sidecar `uv run ruff check . && uv run pyright && uv run pytest` (unchanged, still run).
- [ ] **Step 3:** Signed build as in `update.md` "Making a release" step 3 (key from `%USERPROFILE%\.tauri\paperz-updater.key`, never printed), then `cargo run -p xtask -- release-files <notes.txt>` with short Vietnamese notes of 0.1.3.
- [ ] **Step 4:** Tell the maintainer the installer paths and SHA-256; install only after they close the app and agree. No push, no GitHub release, no `latest.json` commit until they say the test is ok.
- [ ] **Step 5:** `update.md`: tick the 0.1.3 interface items built.
