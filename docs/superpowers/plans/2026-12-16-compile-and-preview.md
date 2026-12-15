# Compile and PDF preview Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Compile a LaTeX project from write mode and show the PDF, the log messages and
project images/PDFs in the right pane (spec §8 step 7).

**Architecture:** `paperz-core::projects` gains the engine setter, a byte reader and the
"last good PDF" (`.paperz/preview.pdf`). `paperz-pipeline::projects` compiles a project from its
metadata with the existing runner, makes log file names project-relative and copies a good PDF
to the preview. A `Latest` helper in the pipeline keeps one compile per project and stops the
older one when a new one starts. Tauri commands stay thin; PDF bytes go to the UI as a raw
`tauri::ipc::Response`. The UI renders pages with `pdfjs-dist` behind a small module that tests
mock.

**Tech Stack:** Rust (tokio, tauri 2), React 19 + TypeScript, CodeMirror 6, `pdfjs-dist`.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.3, §5.4, §8 step 7.

## Global Constraints

- Black and white only, status by shape; every string through i18n (vi, en); inline SVG icons.
- `pdfjs-dist` is approved (spec §5.3). No other new dependency.
- No network. The user's files are never written by a compile (output in `.paperz/build`).
- Library code: `thiserror`, no `unwrap`/`expect` without a reason.
- Tauri commands are thin and `async`.

## Review Focus

- A compile started while one runs for the same project: the old one stops (its process tree
  killed), the new one runs, the UI ignores the old answer. Test: `Latest` with two runs.
- A failed compile that still writes a PDF must not replace the preview. Test in pipeline:
  only `Success` copies to the preview (unit test on `keep_preview`).
- Log file names as TeX writes them (`./main.tex`, `main.tex`, `chapters\intro.tex`, absolute
  paths inside the project, paths outside it) → project-relative with `/`, or `None`.
- No TeX on the machine → the PDF pane says so and points to Settings, not a raw error.
- Unsaved edits when compiling → saved first; if the save fails, no compile.

---

### Task 1: core — engine, bytes, preview

**Files:** `crates/core/src/projects.rs`, `crates/core/tests/projects.rs`

**Produces:**
- `Projects::set_engine(&self, id, engine) -> Result<ProjectMeta, ProjectError>`
- `pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;`
- `Projects::read_bytes(&self, id, path) -> Result<Vec<u8>, ProjectError>` (`TooLarge` above
  the cap, same path checks as `read_text`)
- `pub const PREVIEW_FILE: &str = ".paperz/preview.pdf";`
- `Projects::save_preview(&self, id, pdf: &Path) -> Result<(), ProjectError>` (atomic copy)
- `Projects::read_preview(&self, id) -> Result<Option<Vec<u8>>, ProjectError>`
- `Projects::export_preview(&self, id, dest: &Path) -> Result<(), ProjectError>` (`NotFound`
  when there is no preview)

Tests: `set_engine_is_saved`, `bytes_of_a_file`, `bytes_refuse_paths_outside`,
`preview_round_trip` (none → `None`; saved → same bytes; export writes them).

### Task 2: pipeline — compile a project, one at a time

**Files:** `crates/pipeline/src/projects.rs`, `crates/pipeline/src/latest.rs` (new),
`crates/pipeline/tests/projects.rs`, `crates/pipeline/tests/latest.rs`

**Produces:**
- `ProjectCompile { status: CompileStatus, messages: Vec<LogMessage>, log: String, millis: u64,
  preview: bool }` (Serialize, JsonSchema); `preview` = a good PDF is there to show.
- `ProjectCompileError { Project(ProjectError), Compile(CompileError) }`
- `async fn compile_project(projects, tex: &TexInstall, id, timeout: Duration)
  -> Result<ProjectCompile, ProjectCompileError>`
- `fn project_file(file: &str, project_dir: &Path) -> Option<String>` (pub, for tests)
- `Latest::default()`, `async fn run<T>(&self, key: &str, work: impl Future<Output = T>)
  -> Option<T>`: a newer `run` with the same key makes the older one return `None` (its future
  dropped); runs with one key never overlap; other keys run side by side.

Tests: `later_run_supersedes`, `runs_with_one_key_do_not_overlap`, `other_keys_run_together`,
`log_files_become_project_paths` (cases from Review Focus), and
`#[ignore] compiles_a_new_project` (real TeX).

### Task 3: app commands

**Files:** `src-tauri/src/{state.rs,commands.rs,main.rs}`, `xtask/src/main.rs`,
`ui/src/api/commands.ts`

Commands: `compile_project(project_id) -> ProjectCompile` (rejects `no_tex`,
`main_missing`, `tool_missing:<program>`, `cancelled` when superseded),
`set_project_engine(project_id, engine) -> ProjectMeta`, `project_preview(project_id)
-> Response` (empty body = none), `read_project_bytes(project_id, path) -> Response`,
`export_project_pdf(project_id, dest)`. `xtask` `Api` gains `project_compile`.
UI wrappers: `compileProject`, `setProjectEngine`, `projectPreview` (→ `Uint8Array | null`),
`readProjectBytes`, `exportProjectPdf`, `pickSavePdf`.

### Task 4: UI — compile hook, log list, editor marks

**Files:** `ui/src/write/useCompile.ts`, `ui/src/write/CompileLog.tsx`,
`ui/src/write/LatexEditor.tsx`, `ui/src/write/EditorPane.tsx`, tests.

- `useCompile(api, projectId, save)` → `{ state: idle|running|done|error, result, previewVersion,
  compile() }`; `compile` saves first (no compile if the save fails), drops `cancelled`
  answers and answers for another project.
- `CompileLog`: errors, then warnings, then info, shape marks (filled square error, outline
  triangle warning, outline circle info); click → `onOpen(file, line)`; raw log in `<details>`.
- `LatexEditor`: `onCompile` on Mod-Enter; `marks: number[]` → hatched gutter markers.
- Auto compile (off by default, remembered): 1.5 s after typing stops, save and compile.

### Task 5: UI — PDF pane

**Files:** `ui/src/write/pdfjs.ts`, `ui/src/write/PdfView.tsx`, `ui/src/write/PdfPane.tsx`,
`ui/src/App.tsx`, CSS, locales, tests.

- `pdfjs.ts`: `loadPdf(bytes) → { pages, render(page, canvas, scale) }`, the worker set up via
  Vite `?url`. Tests mock this module.
- `PdfView`: canvases for every page, zoom −/+ and fit width.
- `PdfPane`: toolbar (Biên dịch, engine select, auto, zoom, Lưu PDF), states (no TeX + how to
  fix, never compiled, compiling over the old PDF, failed with the last good PDF kept), the log
  list below; a project image or PDF picked in Files shows here with "Về bản PDF".

### Task 6: docs and full check

`architecture.md` §6.5 commands, §6.6 write mode, §9 `preview.pdf`, §11 pdfjs-dist; spec §8
step 7 "Done."

Decisions open to correction: auto compile off by default with a 1.5 s pause; the main file is
fixed at `main.tex` (no picker yet); the preview copy lives in `.paperz/preview.pdf`.
