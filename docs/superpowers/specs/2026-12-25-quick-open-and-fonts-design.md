# Quick open and new fonts (0.1.5)

Source: `reports/Kế hoạch 0.1.5.md` (local, not committed), items 1 and 2, narrowed in conversation on 2026-12-25.

## Intent

The maintainer wants switching between papers, projects and project files to be faster, **without changing the layout**: the top bar, rail, side panels, Settings, Add paper and New project stay as they are. Separately, the interface should look more modern through its typefaces, without designing a typeface.

## Goals

1. **Quick open** (`Ctrl/Cmd+P`): a search box over the panes that opens a paper, a project, a file of the open project, or a section of the open paper, by keyboard, and goes back to the previous place with `Ctrl+P`, `Enter`.
2. **Fonts:** Be Vietnam Pro for the interface, Literata for reading text, JetBrains Mono for code. All bundled, no network.

## Non-goals

- No breadcrumb, no new top bar row, no Settings overlay, no Library home screen, no Glossary table (all from the report, dropped by the maintainer).
- No command list in quick open ("translate this section", "open settings"): only places to go. No `Ctrl+K`.
- No `Ctrl+Tab` switcher (offered as an extra; not taken).
- The translated PDF's font (Noto Serif in `paperz-pipeline::tex::fonts`) does not change: a change would alter how the overlay text fits.
- No change to type sizes or spacing beyond what the new faces need to keep things where they are.

## Anti-goals

- Anything that moves or resizes existing chrome, or takes reading room (0.1.3 gave that room back on 125–150 % laptops).
- Quick open stealing keys from the LaTeX editor or text fields in a way that breaks typing.
- Text that overflows or clips anywhere after the font change.

## Approaches considered

- **A. Quick open popup, `Ctrl+P`, recent first (picked).** One keyboard path for nearby and far places; shown only when asked for.
- B. Keyboard shortcuts plus a "Recent" list in the Library panel. Smallest, but still a hunt through a panel in a large library, and it adds a block to the panel.
- C. `Ctrl+Tab` cycling through recently opened items. Fastest between two or three things, cannot find anything else.

## Quick open

**Opening and closing.**
- `Ctrl+P` (`Cmd+P` on macOS) anywhere in the app opens it, including when focus is in the CodeMirror editor or a TipTap edit; `preventDefault` so the webview's print dialog never shows. Pressed again while open, it closes.
- `Esc` closes it and only it (it stops the event, like the existing menus, so the App's Escape handler does not also close Add paper or Settings). Clicking outside closes it. Focus returns to where it was.
- It is a box near the top centre of the window, over the panes (no dimming of the whole window beyond a light scrim, styled from existing tokens), about 560 px wide, max 60 % of the window height, narrower on a narrow window. It does not move or resize anything under it.

**What it lists.**
- Entries: papers (`listPapers`), projects (`listProjects`), the files of the open project (`projectTree` of the open project, files only, folders as path prefixes), and the sections of the open paper (the `sections` App already loads). Each row: a small kind icon (existing Iconoir set: library/files/contents), the name, and a muted secondary line (a file's folder, a section's paper, a project's paper title when `source_doc` is set).
- **Empty query:** recently opened items, most recent first, with the item open now left out, so `Ctrl+P`, `Enter` returns to the previous place. Then, if the recent list is short, the open project's files and the open paper's sections fill the rest (the builder picks a sensible cap, e.g. 50 rows).
- **With a query:** fuzzy match (subsequence, case- and Vietnamese-diacritic-insensitive: compare after NFD and stripping combining marks, `đ`→`d`) over name and, for files, the path. Rank: prefix of a word > contiguous > subsequence; recent items get a boost; ties by kind order paper, project, file, section. Matched characters are shown bold and underlined (as the Search panel marks hits). Filtering is client side and synchronous.
- Loading: lists App already has are used as they are; nothing new is fetched on each keystroke. A list still loading shows what is there; a failed one is left out silently.

**Keyboard and pointer.** `↑`/`↓` move (wrapping), `Enter` opens, `Home`/`End` not needed. The first row is selected when the list changes. Hovering selects, clicking opens. ARIA combobox + listbox pattern (`role="combobox"`, `aria-activedescendant`, `role="option"`).

**What opening does** (through the App's existing handlers, so saving first and mode switching behave as today):
- Paper → `openPaper(id)` (read mode).
- Project → write mode at the file last opened in that project (the newest file entry for it in the recent list, if that file still exists), else at its `main_file`; the open project itself keeps its open file. *(Call made in writing the design: `openProject(id)` alone would show the blank "pick a file" editor for another project, which defeats going back. The Library panel's project click is not changed.)*
- File → `openProject(projectId, path)` for a text file, in whichever project it belongs to; an image or PDF goes to the preview pane as clicking it in Files does (`previewKind`).
- Section → the same as choosing it in the Contents panel, plus switching to read mode and the text view if needed.
- If the unsaved-file save fails, the existing behaviour holds (the file stays open, its error shows); quick open just closes.

**Recent list.** Kept in `localStorage["paperz.recent"]`: up to 20 entries `{ kind, id, projectId? }`, newest first, deduplicated, written whenever a paper, project or file is opened by any route (panel click, search hit, quick open). Text files and previewed images/PDFs are both recorded. "The item open now", left out of the empty-query list, is the open paper in read mode and the open file in write mode (its project row stays, lower down). Entries whose paper, project or file no longer exists are skipped when shown and dropped on the next write. To check files of projects other than the open one, quick open fetches `projectTree` once, when it opens, for each other project that has file entries in the recent list (local calls, at most a few); until they answer those rows are not shown. *(Call made in writing the design.)* Read leniently: unreadable data is replaced by an empty list (as `shell/layout.ts` repairs its state). Sections are not recorded (they belong to the paper).

**Where it lives.** `ui/src/shell/QuickOpen.tsx` (the component), `ui/src/shell/recent.ts` (load/save/record), `ui/src/shell/fuzzy.ts` (normalising and scoring). App wires the key, the lists and the open handlers. Strings in `vi.json`/`en.json` (placeholder text, kind names for screen readers, "nothing found"). Colours from tokens only. The shortcut is mentioned in the tooltip of the Library rail icon, e.g. "Thư viện (Ctrl+P để mở nhanh)", matching how `Ctrl+B` appears in `shell.togglePanel`.

**Tests** (Vitest, Testing Library, as the existing ones): fuzzy normalising and ranking (diacritics, `đ`, prefix beats subsequence); recent list record/dedupe/cap/repair; QuickOpen: opens on `Ctrl+P` with `preventDefault`, Esc closes without closing a screen underneath, arrows and Enter call the right handler per kind, empty query puts the previous item first and leaves out the open one, a deleted item is not shown.

## Fonts

| Role | Now | New | Package (all OFL-1.1, 5.3.1) |
|---|---|---|---|
| Interface (`--sans`) | Inter 400/600 | **Be Vietnam Pro** 400/600 (static) | `@fontsource/be-vietnam-pro` |
| Reading (`--serif`) | Noto Serif 400/700 | **Literata** (variable, 400–700 and italic) | `@fontsource-variable/literata` |
| Code (`--mono`) | `ui-monospace, Cascadia Mono, Consolas` | **JetBrains Mono** 400/700, then the current fallbacks | `@fontsource/jetbrains-mono` (or `-variable`) |
| Brand | DM Sans 600 | unchanged | |

- Only the weights and styles the CSS uses are imported in `main.tsx` (check every `font-weight` and `font-style` in `styles.css` for each family, including italic in the reader and bold in the editor highlight style). Import the Vietnamese and Latin subsets (Fontsource's default CSS covers both).
- Inter and Noto Serif packages are removed if nothing else uses them (`@fontsource/inter`, `@fontsource/noto-serif`); `--aui-font` follows `--sans` already.
- Sizes stay. Be Vietnam Pro is wider than Inter at the same size: the builder checks the places with fixed widths or one-line labels (rail tooltips, top bar buttons and `.mode-label`, segmented controls, side panel rows, badges, Settings rows, the compile log, the LaTeX editor gutter) at 100 % and at the narrow layout, and fixes overflow by allowing ellipsis where there already is one, never by enlarging chrome. The builder does not run scripted clicks or screenshots for this (maintainer's standing preference): it reads the CSS for fixed widths and one-line labels, fixes what is clearly at risk, and ends with a short checklist of those places for the maintainer to look at in `cargo tauri dev`. What the maintainer finds clipped comes back as fixes.
- Weights to import, from reading `styles.css` (the builder confirms): Be Vietnam Pro 400, 600 and 700 (`.hit mark` and other bold), Literata variable roman and italic, JetBrains Mono 400, 700 and italic (the editor's highlight style).
- Reading line-height is already 1.7 (`.sheet`); keep it. Check Literata's x-height against KaTeX inline math in the reader and editor (KaTeX keeps its own fonts); if math looks too large or small next to it, adjust only the KaTeX scale in the reader.
- CodeMirror and code blocks use `--mono`.
- Docs: update the font lines of `docs/superpowers/specs/2026-12-15-ui-design.md` (§ look) and `architecture.md` §6.6 (look) and §11 (licenses), and credit the fonts where the README credits Iconoir, if it lists third-party assets.

## Constraints

From `AGENTS.md`: strict TypeScript, i18n for every visible string (vi, en), colours only from `styles.css` tokens, status by shape, `components/ui/` untouched, new dependencies OFL/MIT with the reason in the PR, `pnpm lint`, `pnpm typecheck`, `pnpm test` pass. No network: fonts are bundled by Fontsource. No change to Rust, the schema or prompts. No scripted clicking of the maintainer's window to check small UI details (memory); checks are tests plus reading the CSS.

## Left to the builder

The cap on rows, the exact scoring weights, the popup's exact width and offset, the kind icons from the existing set, and whether JetBrains Mono comes static or variable.
