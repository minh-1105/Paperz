# Workspace shell — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace today's top bar + sidebar layout with the approved Overleaf-style shell (top bar with mode switch and Layout menu, 48 px rail, resizable side panel, two panes with a 28 px divider, state in `localStorage`), and move the library, table of contents, reader and Add paper into it. Step 1 of spec §8.

**Architecture:** A new `ui/src/shell/` folder holds the layout pieces and one pure state module (`layout.ts`) that loads, clamps and saves the shell state. Read-mode content moves to `ui/src/read/` (library panel, contents panel; the reader stays in `Reader.tsx` and gains the divider). `App.tsx` composes them. Write mode exists only as the mode switch, the Files rail entry and empty states; its content comes in steps 6–9. No Rust change, no new dependency.

**Not in this plan** (later steps of spec §8): read actions in the top bar (draft/careful, Dịch mục này, Tạo bản LaTeX), rail entries Search, Glossary, Set aside and Settings, the write-mode Mã/Trực quan toggle and the SyncTeX arrows on the divider. Each step adds its own rail entry and top-bar actions to the components built here.

**Tech Stack:** React 19, TypeScript 6, Vite, Vitest + Testing Library (jsdom), i18next. Plain CSS in `ui/src/styles.css`.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.1 (shell), §5.2 (reader inside the panes), §8 step 1. Reference: `.superpowers/prototype/index.html` (git-ignored; its CSS lines 29–110 and the `topbar()`, `layoutMenu()`, `rail()`, `side()`, `readerView()` functions show the target look; its `<symbol id="i-…">` sprite holds the icons to port).

## Global Constraints

- Black and white only; state by shape (filled/outline, rings, marks), never by colour. No new font.
- Every user-visible string through i18n, keys in both `ui/src/locales/vi.json` and `en.json`. The brand `PaperZ` is not translated.
- No Unicode glyphs or emoji as icons: inline SVG, one stroke width (1.5), `currentColor`, `aria-hidden`; buttons with only an icon get `aria-label` and `title`.
- No modals. Add paper (and later Settings, New project) replace the panes in the main area; `Escape` closes them.
- Sizes: rail 48 px; side panel 180–420 px, default 260; divider 28 px; split 20–80 %, default 50, remembered per mode; top bar 44 px.
- `Ctrl+B` (`Cmd+B` on macOS) toggles the side panel. Clicking the active rail icon closes the panel.
- The whole shell state lives under one `localStorage` key `paperz.shell`; the existing `paperz.translationSide` key keeps working (no migration of the user's swap choice).
- The top bar stays a Tauri drag region (`data-tauri-drag-region` on the bar and its non-interactive children), keeps `Brand` and `WindowControls`.
- No scripted click/screenshot checks of the running app (user's standing rule). Lint, typecheck and Vitest are the checks.
- Commits: Conventional Commits, no `Co-Authored-By`. Work on a branch; ask before merging/pushing.

## Review Focus

1. A `paperz.shell` value that is not JSON, is an old shape, or has out-of-range numbers (width 9999, split −5, unknown mode/panel/layout): the app starts with the defaults for the bad fields, never a blank screen (Task 1 tests).
2. Switching mode with the Contents panel open: write mode shows Files instead (and back), and each mode keeps its own split (Task 1 `panelForMode`, Task 3 test).
3. Layout "left only" / "right only" together with the ⇄ swap: the pane that stays visible is the one the user picked by position, and its header label matches the content (Task 4 test).
4. `Escape` while the Layout menu is open closes the menu only; with Add paper open it closes Add paper; with nothing open it does nothing (Task 5 test).
5. Dragging a resize handle past its limits, or with the keyboard (arrow keys on the focused handle): the value clamps and is saved (Task 2 tests).

---

### Task 1: Shell state (`layout.ts`)

**Files:**
- Create: `ui/src/shell/layout.ts`
- Test: `ui/src/shell/layout.test.ts`

**Interfaces:**
- Produces:
  ```ts
  export type Mode = "read" | "write";
  export type PanelId = "library" | "contents" | "files";
  export type Layout = "both" | "left" | "right";
  export interface ShellState {
    mode: Mode; panel: PanelId; panelOpen: boolean; panelWidth: number;
    split: Record<Mode, number>; layout: Layout;
  }
  export const SHELL_KEY = "paperz.shell";
  export const PANEL_MIN = 180, PANEL_MAX = 420, SPLIT_MIN = 20, SPLIT_MAX = 80;
  export const DEFAULT_SHELL: ShellState; // read, contents, open, 260, {read: 50, write: 50}, both
  export function clampPanelWidth(px: number): number;   // rounds, clamps; NaN → 260
  export function clampSplit(pct: number): number;       // clamps; NaN → 50
  export function panelForMode(panel: PanelId, mode: Mode): PanelId; // contents↔files, library stays
  export function loadShell(storage?: Storage): ShellState;  // never throws
  export function saveShell(state: ShellState, storage?: Storage): void; // never throws
  ```

- [ ] **Step 1: Write the failing tests** (`layout.test.ts`, a fresh in-memory `Storage` per test):
  - `loadShell` on empty storage equals `DEFAULT_SHELL`.
  - `saveShell` then `loadShell` round-trips a non-default state (`write`, `files`, closed, 333, `{read: 30, write: 70}`, `right`).
  - Not JSON (`"{oops"`) → `DEFAULT_SHELL`; `"null"`, `"[]"`, `"42"` → `DEFAULT_SHELL`.
  - Field-wise repair: `{"mode":"edit","panelWidth":9999,"split":{"read":-5},"layout":"middle","panelOpen":"yes"}` → mode `read`, width 420, split `{read: 20, write: 50}`, layout `both`, panelOpen `true`.
  - A loaded `{mode: "write", panel: "contents"}` comes back with panel `files` (panel always matches the mode).
  - `clampPanelWidth(100) === 180`, `(500) === 420`, `(250.6) === 251`, `(NaN) === 260`; `clampSplit(10) === 20`, `(95) === 80`, `(NaN) === 50`.
  - `panelForMode("contents","write") === "files"`, `("files","read") === "contents"`, `("library","write") === "library"`.
  - `saveShell` with a storage whose `setItem` throws does not throw.
- [ ] **Step 2: Run** `cd ui && pnpm test -- src/shell/layout.test.ts` — expected: FAIL (module not found).
- [ ] **Step 3: Implement `layout.ts`.** Parse defensively field by field; unknown fields ignored.
- [ ] **Step 4: Run** the same command — expected: PASS.
- [ ] **Step 5: Commit** `feat(ui): shell state with clamped, remembered layout`.

### Task 2: Icons and the resize handle

**Files:**
- Create: `ui/src/shell/icons.tsx`, `ui/src/shell/ResizeHandle.tsx`
- Test: `ui/src/shell/ResizeHandle.test.tsx`

**Interfaces:**
- Produces:
  ```ts
  export type IconName = "panel" | "library" | "contents" | "files" | "read" | "write" | "layout" | "chevron" | "swap" | "plus";
  export function Icon({ name, size }: { name: IconName; size?: number /* default 16 */ }): JSX.Element;
  // A vertical separator the user drags (pointer) or moves with ←/→ (keyboard).
  export function ResizeHandle(props: {
    label: string;                       // aria-label, e.g. t("shell.resizePanel")
    value: number; min: number; max: number;   // for aria-valuenow/min/max
    step: number;                        // keyboard step (10 px for the panel, 5 % for the split)
    toValue: (clientX: number) => number;  // pointer position → value (caller clamps)
    onChange: (value: number) => void;
    className?: string; children?: React.ReactNode;
  }): JSX.Element;
  ```
- `Icon` paths are copied from the prototype's `#i-panel`, `#i-lib`, `#i-toc`, `#i-files`, `#i-read`, `#i-write`, `#i-layout`, `#i-down`, `#i-swap`, `#i-plus` symbols (viewBox `0 0 24 24`, stroke 1.5, `fill="none"`, `stroke="currentColor"`).
- `ResizeHandle` renders `role="separator"`, `aria-orientation="vertical"`, `tabIndex={0}`; pointer capture on `pointerdown`, `onChange(toValue(e.clientX))` on each `pointermove` until `pointerup`; a `pointerdown` that starts on a `button` inside it (the ⇄ on the divider) does not start a drag. `ArrowLeft`/`ArrowRight` call `onChange(value ∓ step)`.

- [ ] **Step 1: Write the failing tests:** `pointer drag reports toValue of each move` (pointerDown at 100, pointerMove to 150 and 180, pointerUp, then a move to 300 reports nothing more → `onChange` calls `[150-derived, 180-derived]`); `arrow keys step the value` (value 50, step 5: `ArrowRight` → 55, `ArrowLeft` → 45); `a press on a child button does not drag`; `exposes separator semantics` (`role`, `aria-valuenow`, `aria-valuemin`, `aria-valuemax`, `aria-label`).
- [ ] **Step 2: Run** `pnpm test -- src/shell/ResizeHandle.test.tsx` — FAIL.
- [ ] **Step 3: Implement** both files.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(ui): icons and a resize handle for the shell`.

### Task 3: Top bar, Layout menu, rail and side panel

**Files:**
- Create: `ui/src/shell/TopBar.tsx`, `ui/src/shell/LayoutMenu.tsx`, `ui/src/shell/Rail.tsx`, `ui/src/shell/SidePanel.tsx`
- Modify: `ui/src/locales/{vi,en}.json` (keys below), `ui/src/styles.css` (shell rules, after the prototype's lines 29–75 and 52–59, in the app's existing variables)
- Test: `ui/src/shell/TopBar.test.tsx`, `ui/src/shell/Rail.test.tsx`, `ui/src/shell/LayoutMenu.test.tsx`

**Interfaces:**
- Consumes: `Mode`, `PanelId`, `Layout` (Task 1); `Icon`, `ResizeHandle` (Task 2); `Brand`, `WindowControls`, `WindowActions` (existing).
- Produces:
  ```ts
  TopBar(props: { title: string; mode: Mode; onMode(m: Mode): void; panelOpen: boolean; onTogglePanel(): void;
    layout: Layout; onLayout(l: Layout): void; paneNames: [string, string] /* left, right as shown */;
    onSwap?: () => void /* read mode only */; tag?: React.ReactNode /* e.g. the PDF tag */;
    windowActions: WindowActions })
  LayoutMenu(props: { layout: Layout; onLayout(l: Layout): void; panelOpen: boolean; onTogglePanel(): void;
    paneNames: [string, string]; onSwap?: () => void; onClose(): void })
  Rail(props: { mode: Mode; panel: PanelId; panelOpen: boolean; onPanel(p: PanelId): void /* caller decides open/close */ })
  SidePanel(props: { title: string; tools?: React.ReactNode; width: number; onWidth(px: number): void; children: React.ReactNode })
  export function railClick(state: { panel: PanelId; panelOpen: boolean }, clicked: PanelId): { panel: PanelId; panelOpen: boolean };
  ```
  `railClick` (in `Rail.tsx`): the open active panel → closes; anything else → that panel, open.
- Top bar order (spec §5.1): Brand · panel toggle (icon `panel`, title "…(Ctrl+B)") · title (ellipsis, drag region) · mode switch (segmented, two buttons with `aria-pressed`, icons `read`/`write`) · grow · tag · **Bố cục** button (icon `layout` + chevron, `aria-expanded`) with `LayoutMenu` under it · `WindowControls`.
- Layout menu: caption "Hiển thị"; three radio items (`role="menuitemradio"`, `aria-checked`): "{left} & {right}", "Chỉ {left}", "Chỉ {right}" with `paneNames`; separator; "Bảng bên" (`menuitemcheckbox`); in read mode "Đổi bên gốc / dịch" (calls `onSwap`, closes). Choosing an item calls the handler and `onClose`. Clicking outside closes it (listener on `document` `pointerdown`). `Escape` closes it through a `keydown` listener on `document` in the capture phase that calls `stopPropagation`, so the app's `Escape` (Task 5) does not also run.
- Rail: read → Library, Contents; write → Library, Files. Each `aria-pressed` when it is the open panel.
- i18n keys (vi / en): `shell.togglePanel` "Ẩn/hiện bảng bên (Ctrl+B)" / "Show or hide the side panel (Ctrl+B)"; `shell.mode` "Chế độ" / "Mode"; `shell.read` "Đọc & dịch" / "Read & translate"; `shell.write` "Viết LaTeX" / "Write LaTeX"; `shell.layout` "Bố cục" / "Layout"; `shell.show` "Hiển thị" / "Show"; `shell.both` "{{left}} & {{right}}"; `shell.only` "Chỉ {{name}}" / "Only {{name}}"; `shell.sidePanel` "Bảng bên" / "Side panel"; `shell.swap` "Đổi bên gốc / dịch" / "Swap original / translation"; `shell.tools` "Công cụ" / "Tools"; `shell.library` "Thư viện" / "Library"; `shell.contents` "Mục lục" / "Contents"; `shell.files` "Tệp của dự án" / "Project files"; `shell.resizePanel` "Đổi độ rộng bảng bên" / "Resize side panel"; `shell.resizePanes` "Đổi tỉ lệ hai bên" / "Resize panes". Remove `topbar.swap`, `topbar.swapHint` (moved).

- [ ] **Step 1: Write the failing tests:**
  - `Rail.test`: `railClick({panel:"contents",panelOpen:true},"contents")` → closed; `({panel:"contents",panelOpen:false},"contents")` → open; `({panel:"contents",panelOpen:true},"library")` → library, open. Rendering read mode shows buttons named Library and Contents, write mode Library and Project files; the open panel's button has `aria-pressed="true"`.
  - `TopBar.test`: clicking "Viết LaTeX" calls `onMode("write")`; the read button has `aria-pressed="true"` in read mode; the panel toggle calls `onTogglePanel`; "Bố cục" opens a menu (`role="menu"`) and sets `aria-expanded="true"`.
  - `LayoutMenu.test`: with `paneNames ["Bản gốc","Bản dịch"]` the items read "Bản gốc & Bản dịch", "Chỉ bản gốc", "Chỉ bản dịch" (lower-cased name after "Chỉ"); the current layout item has `aria-checked="true"`; clicking "Chỉ bản dịch" calls `onLayout("right")` then `onClose`; no swap item when `onSwap` is undefined; a `pointerdown` on `document.body` calls `onClose`.
- [ ] **Step 2: Run** `pnpm test -- src/shell` — FAIL.
- [ ] **Step 3: Implement** the four components, styles and i18n keys.
- [ ] **Step 4: Run** `pnpm test -- src/shell` — PASS; `pnpm lint && pnpm typecheck` clean.
- [ ] **Step 5: Commit** `feat(ui): top bar with mode switch and layout menu, rail and side panel`.

### Task 4: Reader inside the two panes

**Files:**
- Modify: `ui/src/Reader.tsx`, `ui/src/Reader.test.tsx`, `ui/src/styles.css` (`.sheet`, `.row` rules)
- Test: `ui/src/Reader.test.tsx`

**Interfaces:**
- Consumes: `Layout`, `clampSplit`, `SPLIT_MIN`, `SPLIT_MAX` (Task 1); `ResizeHandle`, `Icon` (Task 2).
- Produces:
  ```ts
  Reader(props: { view: SectionView; summary?: SectionSummary; translationSide: Side;
    layout: Layout; split: number; onSplit(pct: number): void; onSwap(): void })
  export function readerColumns(layout: Layout, split: number): string;
  // "both" → `${split}% 28px 1fr`, "left" → "1fr 28px 0", "right" → "0 28px 1fr"
  ```
- Every row (labels row included) becomes three cells: left, a divider cell, right; the sheet sets `grid-template-columns: readerColumns(...)` once (CSS variable `--cols` on `.sheet`, rows use `var(--cols)`), so the divider runs the full height. The labels row is sticky at the top; its divider cell holds the ⇄ button (`Icon swap`, `aria-label`/`title` = `t("shell.swap")`, calls `onSwap`). The divider cells together act as the split handle: the labels-row divider is a `ResizeHandle` (`label = t("shell.resizePanes")`, step 5, `toValue` = pointer x relative to the sheet's left edge as % of its width, clamped by the caller). A hidden side (`left`/`right` layout) renders its cells empty with `aria-hidden` (no text in the DOM for screen readers), so rows keep their alignment.
- Which content is left/right still follows `translationSide`; `layout` hides by position.

- [ ] **Step 1: Write the failing tests** (existing ones keep passing with the new props: `layout="both" split={50}`):
  - `readerColumns("both", 35) === "35% 28px 1fr"`, `("left", 35) === "1fr 28px 0"`, `("right", 35) === "0 28px 1fr"`.
  - `layout "right" with translation on the right shows only the translation`: the original paragraph's text is not found by `getByText` (hidden cells empty), the translation is; the visible header label is "Bản dịch".
  - `layout "right" with translationSide "left"`: only the original is visible (position wins).
  - `the divider's swap button calls onSwap`.
  - `ArrowRight on the pane separator calls onSplit(55)` when `split` is 50.
- [ ] **Step 2: Run** `pnpm test -- src/Reader.test.tsx` — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(ui): reader in two panes with a divider to swap and resize`.

### Task 5: Compose the shell in `App`; library and contents panels; write-mode empty states

**Files:**
- Create: `ui/src/read/LibraryPanel.tsx`, `ui/src/read/ContentsPanel.tsx` (the two halves of today's `Sidebar.tsx`), `ui/src/App.test.tsx`
- Delete: `ui/src/Sidebar.tsx`, `ui/src/Sidebar.test.tsx` (tests move to `ui/src/read/LibraryPanel.test.tsx`, `ContentsPanel.test.tsx`, same assertions)
- Modify: `ui/src/App.tsx`, `ui/src/locales/{vi,en}.json`, `ui/src/styles.css` (remove `.sidebar*` rules no longer used)

**Interfaces:**
- Consumes: everything above; `api/commands` as today.
- Produces:
  ```ts
  LibraryPanel(props: { papers: AsyncState<PaperSummary[]>; selected: string | null; onSelect(id: string): void; onAdd(): void; adding: boolean })
  ContentsPanel(props: { overview?: AsyncState<PaperOverview>; section: string | null; onSection(id: string): void })
  ```
  Library panel: head "Thư viện" with a `plus` icon button "Thêm bài" (opens Add paper); list as today. Contents panel: head "Mục lục" with `translated/total` for the paper; list as today; with no paper open, the text `main.pickPaper`. Files panel (write): head "Tệp của dự án", body `write.noProject` "Chưa có dự án LaTeX nào." / "No LaTeX project yet.". Write mode main area: the same empty text centred.
- `App` keeps `ShellState` in `useState(loadShell)` and calls `saveShell` on every change (`useEffect` on the state). Mode switch: `setMode(m)` also maps the panel with `panelForMode`. Rail clicks go through `railClick`. `Ctrl/Cmd+B` on `window` toggles `panelOpen` (`preventDefault`). `Escape`: if the Layout menu is open it closes (handled inside `LayoutMenu`, which stops propagation); else if Add paper is open it closes; else nothing. Pane names for the menu: read → `translationSide === "right" ? [Bản gốc, Bản dịch] : [Bản dịch, Bản gốc]` (existing `reader.original` / `reader.translation` keys); write → `["Trình soạn", "PDF"]` (`write.editor` / `write.pdf`). The title stays the paper title (read) or empty (write).

- [ ] **Step 1: Write the failing tests** (`App.test.tsx`; `vi.mock("./api/commands")` with `listPapers` → one paper, `paperOverview` → two sections, `sectionView` → one paragraph; `vi.mock("@tauri-apps/api/window")`; `localStorage.clear()` before each):
  - `the Contents panel lists the open paper's sections` after clicking the paper in Library.
  - `Ctrl+B hides and shows the side panel` and the choice is in `localStorage["paperz.shell"]` (`panelOpen: false`).
  - `switching to Viết LaTeX shows Project files and the empty state; back to Đọc & dịch shows Contents again`.
  - `Escape closes Add paper` (open via the plus button, press Escape, the Add paper heading is gone); `Escape with the Layout menu open closes only the menu` (Add paper stays open).
  - `a corrupted paperz.shell still renders the library` (`localStorage.setItem("paperz.shell","{oops")`).
  - `LibraryPanel` / `ContentsPanel` tests: the assertions of the deleted `Sidebar.test.tsx`, split by panel.
- [ ] **Step 2: Run** `pnpm test` — FAIL.
- [ ] **Step 3: Implement** the panels and the new `App`; delete `Sidebar.tsx` and its test; drop unused CSS and i18n keys (`sidebar.*` keys that no component uses any more).
- [ ] **Step 4: Run** `pnpm lint && pnpm typecheck && pnpm test` — all pass; `cargo build -p paperz-app` still builds (UI only, sanity).
- [ ] **Step 5: Commit** `feat(ui): Overleaf-style workspace shell`.

### Task 6: Docs and full check

**Files:**
- Modify: `architecture.md` §6.6 (`ui`: shell, `shell/`, `read/`, `paperz.shell` key), `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §8 (mark step 1 built), `README.md` only if it describes the old sidebar.

- [ ] **Step 1:** Update the docs.
- [ ] **Step 2: Run** `cd ui && pnpm gen-types:check && pnpm lint && pnpm typecheck && pnpm test`; `cargo fmt --all --check`. All pass.
- [ ] **Step 3: Commit** `docs: the workspace shell`.
