# Panels from the Top Bar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove the 48 px rail; its panel buttons and Settings move into the top bar, and the side panel always lies over the panes, so the editor/PDF (and the Read panes) get the whole width.

**Architecture:** The rail's entry list and `railClick` move to a new `shell/PanelButtons.tsx` rendered inside `TopBar` (a group of icon buttons, or one menu button under 900 px). `SidePanel` loses its docked branch: it is always the overlay, now resizable, closing on Escape (only itself), outside presses (top bar excluded), every pick and every action that opens a main-area screen. Search keeps its state in `App` across closes. Two shortcuts open Files/Contents and Search.

**Tech Stack:** React 19 + TypeScript (strict), Vitest + Testing Library, i18next, CSS tokens in `ui/src/styles.css`.

**Spec:** `docs/superpowers/specs/2026-12-31-topbar-panels-design.md`

## Global Constraints

- Colours only from tokens in `styles.css`; status by shape; no edits in `src/components/ui/`.
- Every user-visible string through i18n, both `vi.json` and `en.json`.
- Top-bar buttons never carry `data-tauri-drag-region`.
- Nothing else in the layout changes (split, PDF zoom, vertical sizes).
- Files written LF (memory). Run from `ui/`: `pnpm lint`, `pnpm typecheck`, `pnpm test` before the last commit.
- No scripted click/screenshot checks of the real app (memory); unit/App tests only.

## Review Focus

1. Escape typed in a field or menu inside the panel (rename box, Glossary field, a menu): the field/menu handles it first; the panel closes only on an Escape that reaches `document`. Test in Task 3.
2. Opening the Layout menu, switching Read/Write or pressing Settings while a panel is open leaves the panel open (top bar excluded from "outside"). Test in Task 3.
3. Narrow window (< 900 px) with a pending glossary count: the single menu button still shows that something has a count, and the menu lists the count. Test in Task 1.
4. Ctrl+Shift+F typed while the editor has focus: Search opens (the editor does not swallow it, the webview does nothing). Test in Task 5.
5. A Search hit picked, the panel closed, Search reopened: the same query and list are there. Test in Task 4.

---

### Task 1: `PanelButtons` (group and narrow menu)

**Files:**
- Create: `ui/src/shell/PanelButtons.tsx`, `ui/src/shell/PanelButtons.test.tsx`
- Modify: `ui/src/shell/keys.ts` (+ `keys.test.ts`), `ui/src/locales/vi.json`, `ui/src/locales/en.json`, `ui/src/styles.css`
- Delete (at the end of Task 2, once nothing imports it): `ui/src/shell/Rail.tsx`, `ui/src/shell/Rail.test.tsx`

**Interfaces:**
- Produces:
  - `railClick(state: { panel: PanelId; panelOpen: boolean }, clicked: PanelId): { panel: PanelId; panelOpen: boolean }`, moved unchanged from `Rail.tsx`.
  - `panelKey(which: "files" | "search", mac?: boolean): string` in `keys.ts`: `"Ctrl+Shift+E"` / `"⇧⌘E"`, `"Ctrl+Shift+F"` / `"⇧⌘F"`.
  - `PanelButtons(props: { mode: Mode; panel: PanelId; panelOpen: boolean; onPanel: (id: PanelId) => void; badges?: Partial<Record<PanelId, number>>; narrow: boolean })`.

- [ ] **Step 1: Write the failing tests** in `PanelButtons.test.tsx`: move every `railClick` test and every `Rail` test from `Rail.test.tsx` except "has Settings at the bottom", rendering `<PanelButtons narrow={false} …>` instead of `<Rail …>`; same names, same assertions. Add:
  - `"names the shortcut in the Files and Search tooltips"`: hovering/focusing the Files button (write) shows a tooltip containing `"Ctrl+Shift+E"`; Search's contains `"Ctrl+Shift+F"`; Contents (read) contains `"Ctrl+Shift+E"`.
  - `"keeps focus where it was when a button is pressed"`: focus an `<input>` rendered beside it, `fireEvent.mouseDown` on Search → `fireEvent.mouseDown(...)` returned `false` (default prevented) and `document.activeElement` is still the input.
  - `"collapses into one Panels menu in a narrow window"`: `narrow` → no "Thư viện" button; one button named `"Bảng"`; clicking it shows `role="menu"` with `menuitemradio` items "Thư viện", "Mục lục"… (read) and the open one `aria-checked="true"`; clicking "Tìm kiếm" calls `onPanel("search")` and the menu closes; Escape closes the menu without calling `onPanel`.
  - `"marks the narrow button when a panel has a count"`: `narrow`, `badges={{ glossary: 3 }}` → the button's name is `"Bảng, có số đếm"` and it contains a `.dot`; the menu item reads `"Thuật ngữ (3)"`. With `badges={{ glossary: 0 }}` the name is `"Bảng"` and no `.dot`.
  - In `keys.test.ts`: `panelKey("files", false) === "Ctrl+Shift+E"`, `panelKey("search", true) === "⇧⌘F"`.

- [ ] **Step 2: Run them to see them fail**
  Run: `pnpm vitest run src/shell/PanelButtons.test.tsx src/shell/keys.test.ts`
  Expected: FAIL (module `./PanelButtons` not found, `panelKey` not exported).

- [ ] **Step 3: Implement.** `PanelButtons` keeps `Rail`'s `ENTRIES` (same ids, icons, labels, the Library quick-open tooltip) and adds `key?: "files" | "search"` on the Contents, Files and Search entries; their tooltip is `t("shell.withKey", { label, key: panelKey(entry.key) })`. Wide: `<nav className="panel-buttons" aria-label={t("shell.tools")}>` of `.ibtn` buttons with `aria-pressed`, `.badge` as on the rail, `onMouseDown={(e) => e.preventDefault()}`, tooltips `side="bottom"`. Narrow: one `.ibtn` with the `panel` icon, `aria-haspopup="menu"`, `aria-expanded`, and a menu built like `LayoutMenu` (`.menu`, `useDismiss` on the wrapper, `menuitemradio` + `.chk`, icon, label with count via `shell.counted`); choosing calls `onPanel(id)` then closes. Strings: `shell.panels` vi `"Bảng"` / en `"Panels"`, `shell.panelsCounted` vi `"Bảng, có số đếm"` / en `"Panels, with counts"`, `shell.withKey` `"{{label}} ({{key}})"` in both. CSS: `.panel-buttons { display:flex; gap:2px; padding-right:8px; border-right: var(--hair) }`, the pressed look `--wash-strong` with `--ink`, `.ibtn` colour `--muted` → `--ink` on hover/pressed, the rail's badge rule re-targeted to `.panel-buttons .badge`, and `.dot` (6 px `--ink` disc, `box-shadow: 0 0 0 1.5px var(--chrome)`) at the narrow button's top right.

- [ ] **Step 4: Run them to see them pass**
  Run: `pnpm vitest run src/shell/PanelButtons.test.tsx src/shell/keys.test.ts`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git commit -m "feat(ui): panel buttons for the top bar, one Panels menu in a narrow window"`

### Task 2: Top bar hosts the panel buttons and Settings; no rail

**Files:**
- Modify: `ui/src/shell/TopBar.tsx`, `ui/src/shell/TopBar.test.tsx`, `ui/src/App.tsx` (Rail usage ~1422–1430, TopBar props ~1404–1419), `ui/src/App.test.tsx`, `ui/src/styles.css` (remove `.rail*` rules), locales (remove `shell.togglePanel`)
- Delete: `ui/src/shell/Rail.tsx`, `ui/src/shell/Rail.test.tsx`

**Interfaces:**
- Consumes: `PanelButtons`, `railClick` (Task 1).
- Produces: `TopBar` props: adds `panel: PanelId`, `onPanel: (id: PanelId) => void`, `badges?: Partial<Record<PanelId, number>>`, `settingsOpen: boolean`, `onSettings: () => void`; keeps `panelOpen` and `onTogglePanel` (only the Layout menu uses it now).

- [ ] **Step 1: Write the failing tests** in `TopBar.test.tsx`: replace `"toggles the side panel"` with
  - `"shows the panel buttons after the brand, and Settings before the window buttons"`: the button "Thư viện" comes before the radio "Đọc & dịch" in document order; the button "Cài đặt" comes after the button "Bố cục"; clicking "Mục lục" calls `onPanel("contents")`; clicking "Cài đặt" calls `onSettings`; with `settingsOpen` it is `aria-pressed="true"`.
  - `"has no side-panel toggle button"`: no button named `/Ẩn\/hiện bảng bên/`.
  - `"no panel button is a drag region"`: none of the `nav` buttons nor Settings has `data-tauri-drag-region`.
  In `App.test.tsx`, add `"has no rail column"`: `document.querySelector(".rail")` is null.

- [ ] **Step 2: Run to see them fail**
  Run: `pnpm vitest run src/shell/TopBar.test.tsx src/App.test.tsx -t "panel buttons|toggle button|drag region|rail column"`
  Expected: FAIL.

- [ ] **Step 3: Implement.** In `TopBar`, replace the toggle button with `<PanelButtons narrow={narrow} …>`; add the Settings `.ibtn` (icon `settings`, tooltip `settings.title`, `aria-pressed={settingsOpen}`) between the Layout menu and `WindowControls`. In `App`, drop `<Rail>`, pass `panel={shell.panel}`, `onPanel={(id) => update(railClick(shell, id))}`, `badges`, `settingsOpen`, `onSettings` to `TopBar` (same values the rail had). Delete `Rail.tsx`, `Rail.test.tsx`, `.rail*` CSS and the `shell.togglePanel` strings.

- [ ] **Step 4: Run the whole UI suite**
  Run: `pnpm test`
  Expected: PASS (tests that clicked rail buttons find the same names in the top bar).

- [ ] **Step 5: Commit**
  `git commit -m "feat(ui): panel buttons and Settings in the top bar, no rail"`

### Task 3: The side panel always lies over the panes

**Files:**
- Modify: `ui/src/shell/SidePanel.tsx`, `ui/src/shell/layout.ts` (+ `layout.test.ts`), `ui/src/App.tsx` (`picked`, `panelBody`, `<SidePanel>` call), `ui/src/App.test.tsx`, `ui/src/styles.css` (`.side.overlay`), `architecture.md` (line ~337 shell paragraph, ~347/352/354/355 "rail" mentions), `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.1 (rail and side-panel bullets: one line pointing to the new spec)

**Interfaces:**
- Produces: `SidePanel(props: { title: string; tools?: ReactNode; width: number; onWidth: (px: number) => void; onClose: () => void; children: ReactNode })` (no `overlay`; `onClose` required). `DEFAULT_SHELL.panelOpen === false`; `loadShell` always returns `panelOpen: false`.

- [ ] **Step 1: Write the failing tests.**
  - `layout.test.ts`: `"starts with the panel closed whatever was stored"`: storage holding `{ panel: "files", panelOpen: true, mode: "write" }` → `loadShell(storage)` gives `panel: "files"`, `panelOpen: false`.
  - `App.test.tsx`, in a 1300 px window (`innerWidth` 1300):
    - `"lays the panel over the panes in a wide window, closing it after a pick"` (generalise the medium-window test to 1300): `className` contains `overlay`; pick closes; reopen; Escape closes.
    - `"closes the panel after an outline heading is picked"`: write mode with a project open (reuse the setup of the existing outline/`onGoto` test), open Files, click an outline heading → the complementary is gone after `PICK_CLOSE_MS`.
    - `"closes the panel when Add paper or New project opens"`: open Library, click "Thêm paper" → no complementary, the Add paper heading shows; same for "Dự án mới" in write mode.
    - `"Escape closes only the panel, then Settings"`: open Settings, open Library, Escape → no complementary, the Settings heading still shows; Escape again → Settings gone.
    - `"Escape in a field inside the panel does not close it"` (Review Focus 1): start a rename in Library (double-click a row, as the existing rename test), Escape on the textbox → the textbox is gone and the complementary is still there.
    - `"pressing in the top bar keeps the panel open"` (Review Focus 2): open Library; `pointerDown` on the "Bố cục" button, then on the "Viết LaTeX" radio → a complementary is still shown (now "Tệp của dự án"); the Layout menu's "Bảng bên" item is checked.
    - `"the panel can be resized while over the panes"`: the separator named "Đổi độ rộng bảng bên" exists inside the complementary; `ArrowRight` raises `aria-valuenow` by 10 and `savedShell().panelWidth` follows.
    - `"returns focus to the editor after Escape"`: focus a textbox outside (the editor or the Add paper title field), press Ctrl+B, Escape → `document.activeElement` is that element again.
  - Existing tests that expect a panel shown right after `render(<App />)` (the default Contents, and the ones storing `panelOpen: true`): add a helper `openPanel(name: string)` that clicks the top-bar button with that name, call it after render, and change nothing else in them. "Ctrl+B hides and shows the side panel" now starts closed: Ctrl+B shows "Mục lục", Ctrl+B hides it.

- [ ] **Step 2: Run to see them fail**
  Run: `pnpm vitest run src/shell/layout.test.ts src/App.test.tsx`
  Expected: the new tests FAIL.

- [ ] **Step 3: Implement.**
  - `layout.ts`: `DEFAULT_SHELL.panelOpen = false`; `loadShell` sets `panelOpen: false` (stored value ignored; still saved, harmless).
  - `SidePanel`: only the overlay branch. Outside-press exclusion becomes `target?.closest(".topbar")`. The Escape listener (on `document`, bubbling) calls `e.stopPropagation()` before `onClose()` so App's window-level Escape does not also close a screen; it ignores events already `defaultPrevented`. On mount it records `document.activeElement` and focuses the first `input` in `.side-body`, else the `<aside>` (`tabIndex={-1}`); on Escape-close it re-focuses the recorded element if `isConnected`. The `ResizeHandle` moves inside the `<aside>`, `toValue={(x) => clampPanelWidth(x)}` (no rail offset).
  - CSS: `.side.overlay { left: 0 }`; the handle `position: absolute; top: 0; bottom: 0; right: -3px` inside it.
  - `App`: remove `overlay={…}` and the `fit === "wide"` return in `picked()`. In `panelBody()`: `onGoto` also calls `picked()`; `onAdd`, `onNewProject`, `onOpenTex`, `onOpenFolder` and Glossary's `onOpenSettings` call `closePanel()` first, then what they did.
  - Docs: rewrite the architecture.md shell sentence ("a top bar (brand, panel buttons…, Settings, window controls), a side panel lying over the panes, resizable between 180 and 420 px, starting closed, and the main area. `Ctrl/Cmd+B` toggles the panel, `Ctrl/Cmd+Shift+E` Files/Contents, `Ctrl/Cmd+Shift+F` Search"); "rail icon/badge/button" → "top-bar button/badge" in the other lines.

- [ ] **Step 4: Run the whole UI suite**
  Run: `pnpm test`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git commit -m "feat(ui): the side panel lies over the panes at every width, closes after picks and on Escape alone"`

### Task 4: Search keeps its query and hits while closed

**Files:**
- Modify: `ui/src/panels/SearchPanel.tsx`, `ui/src/panels/SearchPanel.test.tsx`, `ui/src/App.tsx`, `ui/src/App.test.tsx`

**Interfaces:**
- Produces: `export type Found` (already defined, now exported); `export interface SearchMemory { query: string; found: Found | null }`; `SearchPanel` props add `memory?: SearchMemory` (initial state) and `onMemory?: (memory: SearchMemory) => void` (called whenever `query` or `found` changes).

- [ ] **Step 1: Write the failing tests.**
  - `SearchPanel.test.tsx` `"starts from the remembered query and hits, and reports changes"`: render with `memory={{ query: "attention", found: { query: "attention", results: <one hit> } }}` → the input's value is `"attention"` and the hit shows at once (before any timer); typing `"x"` calls `onMemory` with `query: "attentionx"`.
  - `App.test.tsx` `"Search shows the same hits after a pick and reopening"` (Review Focus 5): open Search, type a query, wait for a hit, click it (panel closes), click "Tìm kiếm" → the input holds the query and the hit is listed.

- [ ] **Step 2: Run to see them fail**
  Run: `pnpm vitest run src/panels/SearchPanel.test.tsx src/App.test.tsx -t "remembered|same hits"`
  Expected: FAIL.

- [ ] **Step 3: Implement.** `useState(memory?.query ?? "")`, `useState(memory?.found ?? null)`; an effect on `[query, found]` calls `onMemory?.({ query, found })`. In `App`, `const searchMemory = useRef<SearchMemory>({ query: "", found: null })`, passed as `memory={searchMemory.current}` and `onMemory={(m) => { searchMemory.current = m; }}`. The search re-runs after its delay on reopening (fresh results replace the remembered ones).

- [ ] **Step 4: Run the whole UI suite**
  Run: `pnpm test`
  Expected: PASS.

- [ ] **Step 5: Commit**
  `git commit -m "feat(ui): Search keeps its query and hits while the panel is closed"`

### Task 5: Ctrl+Shift+E and Ctrl+Shift+F

**Files:**
- Modify: `ui/src/App.tsx` (the Ctrl+B keydown effect ~385–402), `ui/src/App.test.tsx`

**Interfaces:**
- Consumes: `railClick` (Task 1).

- [ ] **Step 1: Write the failing tests** in `App.test.tsx`:
  - `"Ctrl+Shift+E opens Contents in Read and Files in Write, and closes it again"`: `keyDown(window, { key: "E", code: "KeyE", ctrlKey: true, shiftKey: true })` → complementary "Mục lục"; again → none; switch to Viết LaTeX, again → "Tệp của dự án".
  - `"Ctrl+Shift+F opens Search from inside the editor"` (Review Focus 4): with a project file open in the editor, fire the keydown on the editor's `.cm-content` → complementary "Tìm kiếm", and the event's `defaultPrevented` is true.
  - `"Ctrl+F alone does not open Search"`: `{ key: "f", code: "KeyF", ctrlKey: true }` → no complementary.

- [ ] **Step 2: Run to see them fail**
  Run: `pnpm vitest run src/App.test.tsx -t "Ctrl\\+Shift|Ctrl\\+F alone"`
  Expected: FAIL.

- [ ] **Step 3: Implement.** In the same window `keydown` listener as Ctrl+B: with `(ctrlKey || metaKey) && shiftKey && !altKey`, `e.code === "KeyE"` → `preventDefault()`, `setShell((s) => ({ ...s, ...railClick(s, s.mode === "write" ? "files" : "contents") }))`; `e.code === "KeyF"` → the same with `"search"`. Match on `e.code` (Shift changes `e.key`). Add `!e.shiftKey` to the Ctrl+B branch so Ctrl+Shift+B stays free.

- [ ] **Step 4: Full checks**
  Run: `pnpm lint && pnpm typecheck && pnpm test`
  Expected: all clean; then check the changed files have no CRLF (`git diff --name-only feat/editor-refs-preview | xargs grep -l $'\r'` prints nothing).

- [ ] **Step 5: Commit**
  `git commit -m "feat(ui): Ctrl+Shift+E opens Files or Contents, Ctrl+Shift+F opens Search"`
