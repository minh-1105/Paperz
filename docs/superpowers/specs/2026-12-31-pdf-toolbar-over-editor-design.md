# The PDF toolbar above the editor

Date: 2026-12-31. Status: approved by the user ("đúng"; "đẩy size, lưu sang luôn").

## Intent
More height for the PDF in Write mode. The PDF pane's toolbar (compile, engine, auto-compile,
overlay edits / rebuild original, Original|Translation|Both, zoom, status, log, Save) moves, whole,
from the top of the PDF pane to the same row at the top of the editor pane. The PDF starts at the
top edge; the editor gives up that one row.

## Goals / non-goals / anti-goals
- Goal: the whole toolbar, zoom and Save included, sits above the editor whenever the editor
  pane is shown; the PDF pane has no toolbar row then.
- Non-goal: changing what any control does, the fold-into-"…" behaviour (it now follows the
  editor pane's width), the compile log and status lines (they stay in the PDF pane), Read mode.
- Anti-goal: a layout where the toolbar disappears. When the editor pane is hidden (Layout
  "only PDF", Original|Translation "both" which widens the PDF, a narrow window showing the PDF)
  the toolbar is back above the PDF, as today.

## Approaches
- **Portal (chosen):** the PDF pane keeps building its toolbar; `WritePanes` puts an empty slot
  at the top of the left pane and hands it down through a context; `PdfToolbar` renders into the
  slot with `createPortal` when there is one, in place otherwise. No state moves.
- Lifting the toolbar's state (zoom, view, log, save, compile) up to `App`: a large rewrite of
  `PdfPane`/`PdfView`/`PdfViews` for the same result. Dropped.

## Calls made by Claude
- The slot is above the whole left pane, also when no file is open there (the Blank "pick a
  file" screen): simpler, and Compile stays reachable.
- With Layout "only the editor" the toolbar still shows above the editor (the PDF pane is only
  hidden), so Compile and Save stay at hand.
