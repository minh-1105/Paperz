# Panels from the top bar: no rail, the side panel over the panes

Date: 2026-12-31. Status: proposed. Changes §5.1 of `2026-12-15-workspace-and-latex-design.md`.

## 1. Intent

The user wants more room for the editor and the PDF (and, by the same change, for the two
panes of Read mode). Today the left edge always takes 48 px for the rail, and an open side
panel pushes both panes right by another 180–420 px (260 by default) on windows 1100 px wide
or more. The user said the panel is opened **only when needed**: to jump to a file, a
section, a search hit or a paper, then back to the text. So it does not need to stay beside
the panes, and the rail does not need its own column.

## 2. Goals, non-goals, anti-goals

Goals:
- The panes get the whole width of the window, in both modes, whether a panel is open or not.
- Every panel is still one click away, and a keyboard shortcut away.
- Badges (pending glossary terms, translations set aside) stay visible without opening a panel.

Non-goals:
- No change to what the panels contain (Library, Contents, Files with the outline, Search,
  Glossary, Set aside) or to the panes, the divider, the Layout menu's pane choices.
- No change to vertical space (top bar height, PDF toolbar).
- No pinned / docked panel option. If the user later wants one, it is a new request.

Anti-goals (a failure even if it works):
- A panel that pops open on its own (hover, edge of the window).
- A top bar so crowded that the title or the mode's actions vanish at common widths.
- Losing the badge counts, or a panel that can only be reached with the mouse.

## 3. Constraints

- AGENTS.md: colours only from `styles.css` tokens, status by shape, every string through i18n
  (`vi`, `en`), `src/components/ui/` untouched, icons from Iconoir.
- The top bar is the window's drag region (`data-tauri-drag-region`); buttons in it must not
  carry that attribute.
- Memory `no-unasked-side-effects`: nothing else in the layout changes (PDF zoom, split, etc.).

## 4. Approaches

- **A. Keep the rail, the panel always lies over the panes.** Smallest change (the overlay
  already exists below 1100 px). Gives back the panel's width but keeps the 48 px rail.
- **B. No rail: its icons move into the top bar, the panel always lies over the panes.**
  Gives the panes the whole width. Costs top-bar room, and needs a narrow-window fallback
  for the icons. **Chosen by the user.**
- C. Auto-hide: rail and panel slide out when the pointer reaches the left edge. Dropped: the
  editor's line numbers sit at that edge, so it would open by accident, and nothing shows
  that it exists.

## 5. Design

### 5.1 Top bar

Order, left to right:

```
[brand] [panel buttons] [Đọc|Viết] [view] [title …]   [tag] [actions] [Bố cục ▾] [⚙] [window]
```

- **Panel buttons** replace the single side-panel toggle (`shell.togglePanel` button). They
  are the rail's entries, same icons, same order, same per-mode lists (`ENTRIES` in
  `Rail.tsx`): Read: Library, Contents, Search, Glossary, Set aside; Write: Library, Files,
  Search, Glossary.
  - Same behaviour as the rail (`railClick`): a click opens that panel; a click on the open
    one closes it. `aria-pressed` on the open one; the pressed look is the rail's
    (`--wash-strong`).
  - Badge counts sit on the icon as on the rail today (`.badge`, 99+).
  - Tooltips below (`side="bottom"`), with the shortcut when there is one (§5.3).
  - Size: the top bar's icon-button size (`.ibtn`), a small gap between them, a hairline
    separator after the group.
- **Settings** (⚙) moves from the rail's bottom to just before the window buttons, as an
  icon button with `aria-pressed` while Settings is open. Same action (`onSettings`).
- **Narrow window** (`fit === "narrow"`, under 900 px): the group becomes one button (the
  `panel` icon) that opens a small menu listing the panels with their icons and counts; the
  open one is checked. The menu is built like `LayoutMenu` (same `.menu` styles, Escape and
  outside press close it, arrow keys move). The button shows a dot when any badge is non-zero.
- The Layout menu keeps its "side panel on/off" item.

### 5.2 The panel

- **Always lies over the panes**, at every width: today's `.side.overlay` behaviour becomes
  the only one. `left: 0` instead of `left: 48px` (no rail). It fills the workspace's height
  under the top bar, with the existing edge and shadow.
- **Resizable** while lying over: the drag handle on its right edge stays (180–420 px, width
  remembered in `paperz.shell`), now on the overlay. `toValue` measures from the window's left
  edge (no rail offset).
- **Closes** on:
  - Escape (it closes only the panel: Settings or Add paper open behind it stay open; the
    next Escape closes them, as today), and a press outside it **except anywhere in the top
    bar**, as today (`.topbar` stays excluded): the panel buttons and the narrow menu open and
    close it themselves, the Layout menu's "side panel on/off" item must still work, switching
    Read/Write keeps it open with the mode's panel (`panelForMode`), and dragging the window
    by the bar leaves it alone;
  - a pick, as `picked()` does today below 1100 px, now at every width: a paper or project in
    Library, a section in Contents, a file in Files, a hit in Search, **and** a heading in the
    outline (today it does not close). Not in Glossary or Set aside, where one works in place.
    After a pick, focus goes where the pick leads (the editor, the text);
  - an action in the panel that opens a screen in the main area, so the panel does not cover
    its form: Library's Add paper, New project, Open .tex, Open folder; Glossary's link to
    Settings;
  - Ctrl+B still toggles it.
- **Search keeps its query and hits while closed.** Panels are mounted only while open, so
  today closing wipes `SearchPanel`'s own state; with a close on every hit that would mean
  typing the search again for each hit. Its query and results move up into `App` (or a small
  store), so reopening Search shows the same list. Other panels' half-typed state (a Glossary
  field, Library's error line) may be lost on close, as today below 1100 px.
- **Starts closed** when the app starts, whatever was stored: an open panel would cover the
  text the user is coming back to. The chosen panel (`panel`) is still remembered, so Ctrl+B
  opens the last one.
- Focus: opening a panel from a button or shortcut moves focus into it (its first focusable
  element, or the panel itself); closing it with Escape returns focus to where it was before
  (the editor, typically).

### 5.3 Shortcuts

- Ctrl+B: toggle the last panel (unchanged).
- Ctrl+Shift+E: Files in Write, Contents in Read (opens it, or closes it if it is the open one).
- Ctrl+Shift+F: Search (same toggle).
- Ctrl+P: quick open (unchanged).
- Caught on `window` like Ctrl+B, so they work from the editor. Checked: CodeMirror's default
  keymaps and the app bind neither Ctrl+Shift+E nor Ctrl+Shift+F. On macOS, Cmd instead of Ctrl
  as with the others.

### 5.4 What goes away

- The `Rail` component's column and `.rail` styles; its entry list and `railClick` move to the
  new top-bar group (rename the module, e.g. `shell/PanelButtons.tsx`, keeping `railClick`'s
  tests as they are).
- The wide-window "panel beside the panes" branch of `SidePanel` and the `fit === "wide"`
  exception in `picked()`.
- `ShellState.panelOpen` keeps its meaning while the app runs; it is no longer restored
  (§5.2).

### 5.5 Both modes

Read and Write behave the same. The Read panes gain the same width.

## 6. Docs to update

- `2026-12-15-workspace-and-latex-design.md` §5.1: Rail and side-panel bullets (point here).
- `architecture.md`: wherever it describes the rail or the side panel.
- The i18n files: tooltip strings with shortcuts, the narrow menu's label (vi "Bảng", en
  "Panels") and its "has counts" label for screen readers.

## 7. Calls made by Claude (open to correction)

- The group sits at the left of the top bar, right after the brand, where the panel toggle
  was: the panel opens on the left, under it.
- Settings goes to the right, before the window buttons.
- Under 900 px the icons collapse into one menu; from 900 px up they are always shown (4 or 5
  icons replace one, ~120 px more; the title already gives way first).
- The outline jump closes the panel, like every other pick.
- The panel starts closed at launch.
- Ctrl+Shift+E / Ctrl+Shift+F, as in VS Code.
- A press anywhere in the top bar leaves the panel open (as today).
- Search keeps its query and hits across closes; other panels' unsaved fields do not.
- Opening Add paper, New project, Open .tex, Open folder or Settings from a panel closes it.
- Escape closes the panel first, and only the panel.

## 8. Left to the builder

- Exact spacing, separator and the narrow-menu layout, within the existing tokens and menu
  styles.
- How focus is restored (store `document.activeElement` on open, or the editor's view).
- Test split: unit tests for the narrow menu and shortcuts, `App`-level tests for close on
  pick and start closed. No scripted click/screenshot checks (memory).
