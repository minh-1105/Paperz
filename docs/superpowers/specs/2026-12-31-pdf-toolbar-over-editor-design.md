# The PDF toolbar above the editor

Date: 2026-12-31. Status: approved by the user ("đúng"; "đẩy size, lưu sang luôn").

## Intent
More height for the PDF in Write mode. The PDF pane's toolbar (compile, engine, auto-compile,
overlay edits / rebuild original, Original|Translation|Both, zoom, status, log, Save) moves, whole,
from the top of the PDF pane to the same row at the top of the editor pane. The PDF starts at the
top edge; the editor gives up that one row.

## Goals / non-goals / anti-goals
- Goal: the whole toolbar, zoom and Save included, sits above the editor whenever both panes
  are shown; the PDF pane has no toolbar row then.
- Non-goal: changing what any control does, the fold-into-"…" behaviour (it now follows the
  editor pane's width), the compile log and status lines (they stay in the PDF pane), Read mode.
- Anti-goal: a layout where the toolbar disappears. When the editor pane is hidden (Layout
  "only PDF", Original|Translation "both" which widens the PDF, a narrow window showing the PDF)
  the toolbar is back above the PDF, as today. With only the editor shown (Layout "only the
  editor", a narrow window showing it) the toolbar stays in the hidden PDF pane as before: its
  log and notices open there and would not be seen (review, 2026-12-31). The hide-source button
  of the PDF view sets Layout "only PDF"; choosing Both alone does not.

## Approaches
- **Portal (chosen):** the PDF pane keeps building its toolbar; `WritePanes` puts an empty slot
  at the top of the left pane and hands it down through a context; `PdfToolbar` renders into the
  slot with `createPortal` when there is one, in place otherwise. No state moves.
- Lifting the toolbar's state (zoom, view, log, save, compile) up to `App`: a large rewrite of
  `PdfPane`/`PdfView`/`PdfViews` for the same result. Dropped.

## Calls made by Claude
- The slot is above the whole left pane, also when no file is open there (the Blank "pick a
  file" screen): simpler, and Compile stays reachable.
- The editor pane keeps at least 280 px while both show, the room of the toolbar's controls
  that never fold (the PDF pane keeps its 280 px first).
- The editor isolates its own layers, so the toolbar's menus open over CodeMirror's search panel.
