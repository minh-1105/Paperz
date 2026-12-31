# PDF Toolbar Above the Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Render the Write-mode PDF toolbar in a slot at the top of the editor pane while that pane is shown.
**Architecture:** `WritePanes` owns the slot element and provides it (or `null` when the left pane is hidden) through `ToolbarHostContext`; `PdfToolbar` portals into it.
**Tech Stack:** React 19 `createPortal`, Vitest + Testing Library.
**Spec:** `docs/superpowers/specs/2026-12-31-pdf-toolbar-over-editor-design.md`

## Global Constraints
- Colours from tokens only; no new strings (the toolbar keeps its label "Công cụ PDF"); LF files.
- `pnpm lint`, `pnpm typecheck`, `pnpm test` from `ui/` before the commit.

## Review Focus
1. Layout "only PDF" (and Both, which sets it): the toolbar is inside the PDF pane. Test in Task 1.
2. The "…" fold menu opens and works from the slot (it is inside the portal). Test in Task 1.

### Task 1: Toolbar slot

**Files:** Create `ui/src/write/toolbarHost.ts`; modify `ui/src/write/WritePanes.tsx` (+ test), `ui/src/write/PdfToolbar.tsx` (+ test), `ui/src/styles.css`, `ui/src/App.test.tsx`.

**Interfaces:** `export const ToolbarHostContext: React.Context<HTMLElement | null>` (default `null`).

- [ ] Step 1: failing tests
  - `PdfToolbar.test.tsx` `"renders into the toolbar host when there is one"`: render `<div data-testid="host" ref={setHost}/>` and a `ToolbarHostContext.Provider value={host}` around `<PdfToolbar label="PDF" buttons={[link()]} />` in a separate subtree → `within(host).getByRole("toolbar", { name: "PDF" })`; opening "…" (fold menu) from there shows its `role="menu"`.
  - `WritePanes.test.tsx` `"puts a toolbar slot over the left pane and hands it to the right one"`: right = a probe that reads the context and renders `String(host?.className)`; with `layout="both"` the probe shows `pane-toolbar` and the slot is inside the first `.pane`; with `layout="right"` it shows `undefined` and there is no `.pane-toolbar`.
  - `App.test.tsx` `"shows the PDF toolbar above the editor, and above the PDF with only the PDF shown"`: write mode with a project (reuse `writeProject`); the toolbar "Công cụ PDF" is inside `.write-panes > .pane:first-child`; choose Bố cục › Chỉ PDF → it is inside the last `.pane`.
- [ ] Step 2: run → FAIL.
- [ ] Step 3: implement. `WritePanes`: `const [host, setHost] = useState<HTMLDivElement | null>(null)`; left pane `<div className="pane-toolbar" ref={setHost} />` before `{left}` only when `layout !== "right"`; wrap `{right}` in `ToolbarHostContext.Provider value={layout === "right" ? null : host}`. `PdfToolbar`: `const host = useContext(ToolbarHostContext)`; return `host ? createPortal(bar, host) : bar`. CSS: `.pane-toolbar { flex: none; display: flex; flex-direction: column }` and `.pane-toolbar:empty { display: none }`; the left `.pane` is a flex column (check it is; else make it one).
- [ ] Step 4: `pnpm lint && pnpm typecheck && pnpm test` → all pass.
- [ ] Step 5: commit `feat(ui): the PDF toolbar sits above the editor while the editor is shown`.
