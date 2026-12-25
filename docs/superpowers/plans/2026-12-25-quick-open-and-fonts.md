# Quick open and new fonts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `Ctrl/Cmd+P` opens a popup that goes to a paper, project, project file or section by keyboard, recent first; the interface uses Be Vietnam Pro, Literata and JetBrains Mono.

**Architecture:** Three pure modules in `ui/src/shell/` (folding and scoring, the recent list in `localStorage`, building and ranking rows) under one component, `QuickOpen.tsx`, that App shows over the panes and wires to its existing open handlers. Fonts change through `@fontsource` imports in `main.tsx` and the `--sans/--serif/--mono` tokens.

**Tech Stack:** React 18 + TypeScript (strict), Vitest + Testing Library, react-i18next, Fontsource.

**Spec:** `docs/superpowers/specs/2026-12-25-quick-open-and-fonts-design.md`

## Global Constraints

- No layout change: nothing in the top bar, rail, panels, Settings, Add paper or New project moves or resizes.
- Every visible string through i18n, both `vi.json` and `en.json`. Colours only from `styles.css` tokens. `src/components/ui/` untouched.
- New dependencies OFL-1.1 only: `@fontsource/be-vietnam-pro`, `@fontsource-variable/literata`, `@fontsource/jetbrains-mono` (5.3.1).
- The translated PDF keeps Noto Serif (`crates/pipeline/assets/fonts`); no Rust, schema or prompt change.
- `cd ui && pnpm lint && pnpm typecheck && pnpm test` pass after each task.
- No scripted clicking or screenshots of the running app.
- Commit per task on `feat/quick-open-and-fonts`, Conventional Commits, no push.

## Review Focus

1. `Ctrl+P` pressed while typing in CodeMirror or the TipTap editor: opens quick open, never the print dialog, never inserts text. → Task 5 test "Ctrl+P is caught before the editor".
2. Esc in quick open while Settings or Add paper is open underneath: only quick open closes. → Task 4 test "Esc closes only quick open".
3. A recent entry whose paper/project/file was deleted: not shown, and `Ctrl+P`, `Enter` goes to the next live entry. → Task 3 test "skips recent entries that are gone".
4. Vietnamese query without diacritics or with `d` for `đ` finds the titled item, and marks land on the right characters. → Task 1 tests.
5. Corrupt `localStorage["paperz.recent"]` (not JSON, wrong shapes): app starts, list is empty or keeps valid entries. → Task 2 test "repairs unreadable data".

---

### Task 1: Folding and fuzzy scoring

**Files:**
- Create: `ui/src/shell/fuzzy.ts`
- Test: `ui/src/shell/fuzzy.test.ts`

**Interfaces:**
- Produces: `fold(text: string): string` (same length as `text`, one folded char per input UTF-16 unit: NFD, combining marks removed, lower case, `đ/Đ`→`d`); `fuzzyMatch(query: string, text: string): { score: number; marks: number[] } | null` (`marks` = indices into `text`; `null` when no match; empty query → `{ score: 0, marks: [] }`).

- [ ] **Step 1: Write the failing tests**
  - `fold("Phương Pháp Đo")` → `"phuong phap do"`; length equals input length.
  - `fuzzyMatch("phuong phap", "Phương pháp mới")` is not null, `marks` = `[0..10]`.
  - `fuzzyMatch("do", "Đo lường")?.marks` = `[0, 1]`.
  - Tiers: score of word-prefix (`"att"` in `"Attention Is All"`) > contiguous mid-word (`"ten"` in `"Attention"`) > subsequence (`"atn"` in `"Attention"`).
  - `fuzzyMatch("xyz", "Attention")` → `null`.
  - Query whitespace: contiguous match tried with the query as typed (trimmed); subsequence tried with spaces removed.
- [ ] **Step 2: Run** `cd ui && pnpm vitest run src/shell/fuzzy.test.ts` → FAIL (module missing).
- [ ] **Step 3: Implement** in `fuzzy.ts`. Tiers: word-prefix 3, contiguous 2, subsequence 1; `score = tier * 1000 - firstIndex` (subsequence also minus the gap span). Fold per character so indices map back.
- [ ] **Step 4: Run** the same command → PASS.
- [ ] **Step 5: Commit** `feat(ui): fold Vietnamese text and score fuzzy matches for quick open`

### Task 2: Recent list

**Files:**
- Create: `ui/src/shell/recent.ts`
- Test: `ui/src/shell/recent.test.ts`

**Interfaces:**
- Produces:
  ```ts
  export type RecentEntry =
    | { kind: "paper"; id: string }
    | { kind: "project"; id: string }
    | { kind: "file"; id: string; projectId: string }; // id = path in the project
  export const RECENT_KEY = "paperz.recent";
  export const RECENT_MAX = 20;
  export function sameEntry(a: RecentEntry, b: RecentEntry): boolean;
  export function loadRecent(storage?: Storage): RecentEntry[];
  export function recordRecent(entry: RecentEntry, keep?: (e: RecentEntry) => boolean, storage?: Storage): RecentEntry[];
  export function lastFileOf(recent: RecentEntry[], projectId: string): string | null;
  ```
  `recordRecent` puts `entry` first, removes equal entries and those `keep` rejects, caps at 20, saves, returns the new list. Storage errors are swallowed (as `projectState.ts`).

- [ ] **Step 1: Write the failing tests** (with a `Map`-backed fake `Storage`, as `projectState.test.ts` does if it does; otherwise `localStorage.clear()` in `beforeEach`):
  - record three, newest first; recording an existing one moves it to the front without duplicating.
  - 25 records → 20 kept, oldest dropped.
  - `keep` returning false for one entry drops it on that write.
  - "repairs unreadable data": `"not json"` → `[]`; `[{kind:"paper",id:"a"},{kind:"file",id:"x"},{kind:"other"},5]` → only the paper (a file without `projectId` is dropped).
  - `lastFileOf` returns the newest file path of that project, `null` when none.
- [ ] **Step 2: Run** `pnpm vitest run src/shell/recent.test.ts` → FAIL.
- [ ] **Step 3: Implement** `recent.ts`.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(ui): remember recently opened papers, projects and files`

### Task 3: Building and ranking quick open rows

**Files:**
- Create: `ui/src/shell/quickList.ts`
- Test: `ui/src/shell/quickList.test.ts`

**Interfaces:**
- Consumes: `fuzzyMatch` (Task 1), `RecentEntry`, `sameEntry` (Task 2); `PaperSummary`, `ProjectMeta`, `FileEntry`, `SectionSummary` from `../api/generated`.
- Produces:
  ```ts
  export type QuickItem =
    | { kind: "paper"; id: string; name: string; detail: string }
    | { kind: "project"; id: string; name: string; detail: string }
    | { kind: "file"; id: string; projectId: string; name: string; detail: string }
    | { kind: "section"; id: string; docId: string; name: string; detail: string };
  export interface QuickSources {
    papers: PaperSummary[];
    projects: ProjectMeta[];
    /** The open project's tree; files only are listed. */
    openProject: { id: string; tree: FileEntry[] } | null;
    /** Other projects' trees, fetched for their recent files; only recent files of these are listed. */
    otherTrees: Record<string, FileEntry[]>;
    openPaper: { docId: string; title: string; sections: SectionSummary[] } | null;
    recent: RecentEntry[];
  }
  export interface Ranked { item: QuickItem; marks: number[] }
  export function buildItems(s: QuickSources): QuickItem[];
  export function rankItems(items: QuickItem[], query: string, recent: RecentEntry[], current: RecentEntry | null, cap?: number): Ranked[]; // cap default 50
  export function entryOf(item: QuickItem): RecentEntry | null; // section → null
  ```
  Details: a file's `name` is its last path part, `detail` its folder (`""` at the root); a section's `detail` is the paper title; a project's `detail` is the title of its `source_doc` paper or `""`; a paper's `detail` is its authors joined by `, ` (first three). Sections whose heading is empty are left out.

- [ ] **Step 1: Write the failing tests**
  - `buildItems` lists files of the open project but not its dirs; lists another project's file only when it is in `recent` and in `otherTrees[projectId]`.
  - Empty query: recent order first (`current` left out), then the open project's files, then the open paper's sections, no duplicates, at most `cap`.
  - "skips recent entries that are gone": a recent paper id not in `papers` is not in the result; the first row is the next live recent entry.
  - In write mode `current` is the open file: the project row is still listed after it would be.
  - Query `"att"` with a paper "Attention Is All You Need" and a file `attn-notes.tex` (both word-prefix): when the file is recent it comes first; when neither is, the paper comes first (kind order paper, project, file, section).
  - Query `"atn"`: a paper "Attention" (subsequence only) is listed; a section "ATN layers" (word-prefix) ranks above it.
  - A file matched only through its folder path (`"figs"` → `figs/plot.pdf`) is listed, with `marks` empty for the name.
- [ ] **Step 2: Run** `pnpm vitest run src/shell/quickList.test.ts` → FAIL.
- [ ] **Step 3: Implement.** Recent boost +500 to a matched item's score (less than one tier). Files are matched on `name` first, else on the full path.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(ui): build and rank quick open rows`

### Task 4: QuickOpen component

**Files:**
- Create: `ui/src/shell/QuickOpen.tsx`
- Test: `ui/src/shell/QuickOpen.test.tsx`
- Modify: `ui/src/locales/vi.json`, `ui/src/locales/en.json` (new `quickOpen` group), `ui/src/styles.css` (a `.quick-open` block near the other popups)

**Interfaces:**
- Consumes: Tasks 1–3; `useDismiss` (`shell/useDismiss.ts`), `Icon` (`shell/icons.tsx`: `library` for paper, `tex` for project, `files` for file, `contents` for section).
- Produces:
  ```ts
  interface Props {
    sources: Omit<QuickSources, "otherTrees">;
    current: RecentEntry | null;
    loadTree: (projectId: string) => Promise<FileEntry[]>;
    onOpen: (item: QuickItem) => void;
    onClose: () => void;
  }
  export function QuickOpen(props: Props): JSX.Element;
  ```
  On mount it calls `loadTree` once for each project other than `sources.openProject?.id` that has file entries in `sources.recent`; failures are ignored. Input autofocused; `role="combobox"` with `aria-controls` and `aria-activedescendant`; list `role="listbox"`, rows `role="option"` with `aria-selected`. ↑/↓ wrap, Enter opens the selected row then `onClose`, hover selects, click opens. Selection resets to the first row when the query changes. `useDismiss` handles Esc (already stops propagation in capture) and outside press. Focus goes back to the element focused before it opened, on unmount. Marks rendered as `<b><u>` like the Search panel's hits (check `SearchPanel.tsx` for its exact markup and reuse its class). No match: a muted "nothing found" line.
- i18n keys (`vi` / `en`): `quickOpen.label` "Mở nhanh" / "Quick open"; `quickOpen.placeholder` "Tìm bài báo, dự án, tệp hoặc mục" / "Find a paper, project, file or section"; `quickOpen.none` "Không tìm thấy" / "Nothing found"; `quickOpen.kind.paper|project|file|section` "Bài báo|Dự án|Tệp|Mục" / "Paper|Project|File|Section" (screen-reader text before each row's name).
- CSS: fixed, top 12 % of the window, centred, `width: min(560px, calc(100vw - 32px))`, list `max-height: 60vh` with scroll, background/border/shadow/selected-row wash from existing tokens (reuse the tokens the Layout menu uses). A scrim of `var(--scrim)` if such a token exists, else none.

- [ ] **Step 1: Write the failing tests**
  - shows the previous item first with an empty query and leaves out `current`.
  - typing filters; ↓ then Enter calls `onOpen` with the second row's item, then `onClose`.
  - "Esc closes only quick open": render it inside a wrapper with a `keydown` listener on `window`; Esc calls `onClose` and the window listener is not called.
  - calls `loadTree` for another project with recent files, and shows its file once the promise resolves; a rejected `loadTree` leaves the rest of the list.
  - shows "Không tìm thấy" when nothing matches.
- [ ] **Step 2: Run** `pnpm vitest run src/shell/QuickOpen.test.tsx` → FAIL.
- [ ] **Step 3: Implement** the component, strings and CSS.
- [ ] **Step 4: Run** → PASS; then `pnpm lint && pnpm typecheck`.
- [ ] **Step 5: Commit** `feat(ui): quick open popup`

### Task 5: Wire quick open into App

**Files:**
- Modify: `ui/src/App.tsx` (keyboard effect near line 336; open handlers near 505–535 and 709–717; render next to the other overlays)
- Modify: `ui/src/shell/Rail.tsx` (Library tooltip) and `vi.json`/`en.json` (`shell.library` stays; add `shell.libraryQuick` "Thư viện (Ctrl+P: mở nhanh)" / "Library (Ctrl+P: quick open)" used only for the tooltip and `aria-label` of the Library rail button)
- Test: `ui/src/App.test.tsx`

**Interfaces:**
- Consumes: `QuickOpen` (Task 4), `recordRecent`, `loadRecent`, `lastFileOf` (Task 2), `entryOf` (Task 3).
- Behaviour in App:
  - `const [quickOpen, setQuickOpen] = useState(false)`; a `window` `keydown` listener **in the capture phase** for `(ctrl||meta) && !alt && !shift && key.toLowerCase() === "p"`: `preventDefault()`, `stopPropagation()`, toggle. Registered once (no dependency churn).
  - Recording: effects in App, not in every handler: when `docId` changes and is set → `{paper, docId}`; when `project.projectId` changes and is set → `{project, id}`; when `project.file` changes and is set → `{file, file, projectId}`; when `viewing` is set → `{file, viewing.path, viewing.projectId}`. `keep` drops a paper/project entry when its list is loaded (`status === "done"`) and lacks it, and a file of the open project when `tree` is loaded and lacks it.
  - `current`: read mode → `{paper, docId}` if open; write mode → the open file, else `{project, projectId}`.
  - `onOpen(item)`:
    - paper → `openPaper(item.id)`;
    - project → if it is the open project, `openProject(id)`; else `projectTree(id)` (local call), then `openProject(id, file)` with `file = lastFileOf(recent, id)` when that path is a file in the tree, else the project's `main_file`; a failed `projectTree` falls back to `main_file`;
    - file in the open project → `fileActions(projectId).onOpen(item.id)` after switching to write mode if needed (keeps expanded folders); file in another project → `previewKind(path)` ? `openProject(projectId)` then `setViewing({projectId, path})` : `openProject(item.projectId, item.id)`;
    - section → `setScreen(null)`, read mode, `chooseReadView("text")`, `setChosenSection(item.id)`, `setFocus(null)` (`item.docId` is always the open paper).
  - Render `<QuickOpen>` when `quickOpen`, with sources from `papers`, `projects`, `tree`, `paperOverviewState`/`sections` and `loadRecent()` read when it opens; `loadTree = projectTree`.

- [ ] **Step 1: Write the failing tests** (in `App.test.tsx`, following its existing mocks of `api/commands`):
  - "Ctrl+P is caught before the editor": dispatch `keydown` Ctrl+P on an element inside the app; the event's `defaultPrevented` is true and the quick open combobox shows; a second Ctrl+P closes it.
  - opening a paper row from quick open shows that paper (read mode), and records it: reopening quick open lists the previously open paper first.
  - with Settings open, Ctrl+P then Esc leaves Settings open.
- [ ] **Step 2: Run** `pnpm vitest run src/App.test.tsx` → the new tests FAIL.
- [ ] **Step 3: Implement** the wiring above and the Rail tooltip.
- [ ] **Step 4: Run** `pnpm lint && pnpm typecheck && pnpm test` → all PASS.
- [ ] **Step 5: Commit** `feat(ui): open papers, projects, files and sections with Ctrl+P`

### Task 6: Fonts

**Files:**
- Modify: `ui/package.json` + lockfile (add `@fontsource/be-vietnam-pro`, `@fontsource-variable/literata`, `@fontsource/jetbrains-mono`; remove `@fontsource/inter`, `@fontsource/noto-serif` once unused)
- Modify: `ui/src/main.tsx` (imports), `ui/src/styles.css:46-48` (tokens) and any place that names a family directly
- Modify: `README.md:212` (font credits), `architecture.md` §6.6 look line and §11, `docs/superpowers/specs/2026-12-15-ui-design.md` (font lines)

**Interfaces:** none (CSS only).

- [ ] **Step 1: List the weights and styles in use.** `grep -n "font-weight\|font-style\|<em>\|<strong>\|italic" ui/src/styles.css ui/src/write/latexLanguage.ts ui/src/write/LatexEditor.tsx` per family; write the import list from it (expected: Be Vietnam Pro 400, 600, 700; Literata variable roman and italic; JetBrains Mono 400, 700, 400-italic).
- [ ] **Step 2: Install** `cd ui && pnpm add @fontsource/be-vietnam-pro@^5.3.1 @fontsource-variable/literata@^5.3.1 @fontsource/jetbrains-mono@^5.3.1`.
- [ ] **Step 3: Set tokens:** `--sans: "Be Vietnam Pro", system-ui, sans-serif;` `--serif: "Literata Variable", "Literata", Georgia, serif;` `--mono: "JetBrains Mono", ui-monospace, "Cascadia Mono", Consolas, monospace;`. Replace the Inter/Noto imports in `main.tsx`; remove the two packages if `grep -rn "inter\|noto-serif" ui/src` finds nothing else.
- [ ] **Step 4: Read the CSS for overflow risks** at the places the spec lists (rail tooltips, top bar buttons and `.mode-label`, segmented controls, side panel rows, badges, Settings rows, compile log, editor gutter): where a one-line label sits in a fixed width without `text-overflow: ellipsis`, and the parent already truncates elsewhere, add ellipsis; change no sizes. Note every place checked for the maintainer's checklist.
- [ ] **Step 5: Docs:** README credits Be Vietnam Pro, Literata, JetBrains Mono, DM Sans and Noto Serif (the PDF), OFL 1.1; architecture.md §6.6 and §11; ui-design spec font line.
- [ ] **Step 6: Run** `pnpm lint && pnpm typecheck && pnpm test && pnpm build` → PASS (build proves the font files resolve).
- [ ] **Step 7: Commit** `feat(ui): Be Vietnam Pro, Literata and JetBrains Mono`

### Task 7: Architecture notes for quick open

**Files:**
- Modify: `architecture.md` §6.6 (one bullet: quick open, `Ctrl/Cmd+P`, what it lists, recent list in `localStorage["paperz.recent"]`, Esc, what opening does)

- [ ] **Step 1: Write the bullet** in the style of the neighbouring ones.
- [ ] **Step 2: Commit** `docs: quick open in architecture.md`

Then a whole-branch review, and the maintainer's checklist of font places from Task 6 Step 4.
