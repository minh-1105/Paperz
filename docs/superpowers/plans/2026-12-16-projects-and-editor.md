# LaTeX projects, file tree and editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Write mode gets real projects: create an empty LaTeX project, list projects in the Library panel, browse and manage its files in the Files panel (new file/folder, rename, delete with an inline question, upload), and edit text files in a CodeMirror 6 editor with LaTeX highlighting in black and white, saving on Ctrl+S and when switching files, unsaved files marked with a dot, and an outline of the open file.

**Architecture:** `paperz_core::projects` owns the project folders under `<data-dir>/projects/<id>/` (metadata in `.paperz/project.json`) and every file operation, each path resolved inside the project folder and refused otherwise. `paperz_pipeline::projects::new_project` adds the template (`main.tex`) and, for XeLaTeX projects, the bundled fonts. `Engine` moves to `paperz_core::projects` (re-exported where it was) since project metadata names it. Thin Tauri commands. In the UI, write mode state (`projectId`, open file, open folders) lives in a `useProject` hook; `ProjectFiles` is the Files panel; `LatexEditor` wraps CodeMirror.

**Tech Stack:** Rust, Tauri 2 (+ `tauri-plugin-dialog`, already in the tree, for upload), React + TypeScript, CodeMirror 6 (`@codemirror/state`, `@codemirror/view`, `@codemirror/commands`, `@codemirror/language`, `@codemirror/search`, `@codemirror/legacy-modes`; all MIT; approved 2026-12-15, spec §9), Vitest.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §4.3, §5.1 (open folders kept in `localStorage`), §5.3 "Where projects live", "Files", §5.4, §8 step 6.

## Global Constraints

- Every path from the UI is relative to the project folder; refuse absolute paths, `..`, drive prefixes, anything under `.paperz/`, and anything whose real path (after following links) leaves the project folder.
- Delete asks first (inline, under the item); no modals.
- No network. Black and white only (the editor's highlighting too: commands bold, environments underlined, comments grey italic, math on a light grey ground). i18n `vi`/`en`.
- Text files: UTF-8, at most 5 MiB in the editor; others say they cannot be edited here.
- Writes are atomic (temp file + rename) so a crash never leaves half a `.tex`.
- No dependency beyond the six CodeMirror packages.

## Review Focus

1. A path like `../x`, `C:\x`, `/etc`, `.paperz/project.json`, or a link inside the project pointing outside: refused for every operation. → Task 1 `paths_outside_are_refused`, `a_link_leaving_the_project_is_refused` (unix-only link test; Windows covered by the canonical-path check).
2. Switching files with unsaved edits: saved first; if that save fails, the switch does not happen and the error shows. → Task 5 test "switching files saves first; a failed save keeps the file open".
3. Renaming onto an existing name, or creating a file that exists: refused, nothing overwritten. → Task 1 `rename_and_create_never_overwrite`.
4. Deleting the open file (or a folder holding it): the editor closes it without trying to save. → Task 5 test "deleting the open file closes it".
5. A binary or very large file opened: no crash, a line saying it cannot be edited here. → Task 1 `read_text_refuses_binary_and_large`, Task 5 test.

---

### Task 1: Core: `projects`

**Files:** Create `crates/core/src/projects.rs`, `crates/core/tests/projects.rs`; modify `crates/core/src/lib.rs`, `crates/core/src/paths.rs` (`LibraryPaths::projects()`), `crates/pipeline/src/tex/discover.rs` (`pub use paperz_core::projects::Engine;` replacing the enum, `program()` moves with it).

**Interfaces (Produces):**
- `pub enum Engine { PdfLatex, XeLatex, LuaLatex }` with `program()`, serde `snake_case`, JsonSchema.
- `pub struct ProjectMeta { pub id: String, pub name: String, pub created_at: String, pub main_file: String, pub engine: Engine, pub source_doc: Option<String> }` (Serialize, Deserialize, JsonSchema); stored as `.paperz/project.json`.
- `pub struct FileEntry { pub path: String /* '/'-separated */, pub kind: EntryKind /* file | dir */, pub size: u64 }`.
- `pub struct Projects { root: PathBuf }`: `new(root)`, `create(&self, name: &str, engine: Engine) -> Result<ProjectMeta, ProjectError>` (id = lowercase ASCII slug of the name, ≤ 40 chars, `-2`, `-3`… when taken; empty slug → `project`), `list() -> Vec<ProjectMeta>` (newest first; folders without a readable `project.json` skipped), `meta(id)`, `dir(id) -> PathBuf`, `tree(id) -> Vec<FileEntry>` (sorted: folders first, then by name, depth-first; `.paperz` left out), `read_text(id, path) -> String`, `write_text(id, path, text)` (creates no folders; atomic), `create_file(id, path)` (empty), `create_dir(id, path)`, `rename(id, from, to)`, `delete(id, path)` (file or folder, recursive), `import_file(id, source: &Path, dir: &str) -> FileEntry` (copies; name kept, `name (2).ext` when taken).
- `ProjectError::{InvalidPath(String), NotFound(String), Exists(String), NotText(String), TooLarge(String), InvalidId(String), Io(io::Error), Json(serde_json::Error)}`.
- `pub const MAX_TEXT_BYTES: u64 = 5 * 1024 * 1024`.

- [ ] Tests: `create_lists_and_reads_meta` (two projects named "Luận văn" → ids `luan-van`, `luan-van-2`; list newest first), `tree_skips_paperz_and_sorts`, `paths_outside_are_refused` (each of `../x`, `a/../../x`, `/x`, `C:/x`, `.paperz/project.json`, `` for every operation), `a_link_leaving_the_project_is_refused` (`#[cfg(unix)]`), `rename_and_create_never_overwrite`, `write_text_round_trips_utf8`, `read_text_refuses_binary_and_large`, `import_file_keeps_name_and_numbers_clashes`, `delete_removes_folders`. Fail → implement → `cargo test -p paperz-core` and `-p paperz-pipeline` pass. Commit `feat(core): LaTeX project folders and safe file operations`.

### Task 2: Pipeline: `new_project`

**Files:** Create `crates/pipeline/src/projects.rs`, `crates/pipeline/tests/projects.rs`; modify `crates/pipeline/src/lib.rs`.

**Interfaces:** `pub fn new_project(projects: &Projects, name: &str, engine: Engine) -> Result<ProjectMeta, ProjectError>`: creates, writes `main.tex` (template below), and for `XeLatex` installs fonts (`tex::fonts::install_fonts`). Template: `\documentclass[11pt]{article}`, `amsmath`, `amssymb`, `graphicx`, `hyperref`; XeLaTeX adds `FONTSPEC_PREAMBLE`; pdfLaTeX adds `\usepackage[T1]{fontenc}` and `lmodern`; body `\title{<name escaped>}`, `\author{}`, `\date{}`, `\begin{document}\maketitle` … `\end{document}` with one `\section{}` line.

- [ ] Tests: XeLaTeX project has `main.tex` with `fontspec` and the `fonts/` folder; pdfLaTeX has `lmodern` and no `fonts/`; a name with `#` and `&` is escaped in `\title`. Commit `feat(pipeline): new LaTeX project from a template`.

### Task 3: Commands, types, upload

**Files:** `src-tauri/src/state.rs` (`projects: Projects`), `src-tauri/src/main.rs`, `src-tauri/src/commands.rs` (new section), `xtask/src/main.rs` (`project_meta`, `file_entry`, `engine`), generated files, `ui/src/api/commands.ts`.

**Interfaces:** `list_projects`, `new_project(name, engine)`, `project_tree(project_id)`, `read_project_file(project_id, path) -> String`, `write_project_file(project_id, path, text)`, `create_project_file(project_id, path)`, `create_project_dir(project_id, path)`, `rename_project_path(project_id, from, to)`, `delete_project_path(project_id, path)`, `import_project_file(project_id, source, dir) -> FileEntry`. Errors as codes for the UI: `invalid_path`, `exists`, `not_text`, `too_large`, `not_found`; others as messages. TS: `listProjects`, `newProject`, `projectTree`, `readProjectFile`, `writeProjectFile`, `createProjectFile`, `createProjectDir`, `renameProjectPath`, `deleteProjectPath`, `importProjectFile`, `pickUpload(): Promise<string | null>` (dialog `open`, any file).

- [ ] `cargo test -p paperz-app` (codes test `project_errors_become_codes`), clippy, `gen-schema`, `pnpm gen-types`, typecheck. Commit `feat(app): commands for LaTeX projects and their files`.

### Task 4: UI: projects in Library, New project, open a project

**Files:** `ui/src/write/useProject.ts` (+ test), `ui/src/write/NewProject.tsx` (+ test), `ui/src/read/LibraryPanel.tsx` (+ test), `ui/src/App.tsx` (+ test), `ui/src/shell/TopBar.tsx` only if the title needs it, locales, CSS.

**Interfaces:**
- `LibraryPanel` gains `projects: AsyncState<ProjectMeta[]>`, `project: string | null`, `onProject(id)`, `onNewProject()`: a "Dự án LaTeX" sub-label with its own plus, then the projects.
- `screen` gains `"newProject"`: `NewProject({ onCreate(name, engine): Promise<ProjectMeta>, onDone(meta), onCancel })`: name input, engine select (XeLaTeX — tiếng Việt (default), pdfLaTeX — tiếng Anh, LuaLaTeX), **Tạo**; errors inline. After create: write mode, the project opened, `main.tex` open.
- `useProject()` → `{ projectId, openProject(id), file, openFile(path), … }` with `localStorage["paperz.project"] = { projectId, file, open: string[] /* open folders */ }`, repaired when unreadable. Title bar shows the project name in write mode.

- [ ] Tests: Library lists projects and opens one (write mode, title = name); New project creates and opens `main.tex`; the stored state survives a reload and a bad stored value falls back. Commit `feat(ui): LaTeX projects in the Library and New project`.

### Task 5: UI: Files panel and editor

**Files:** `ui/src/write/ProjectFiles.tsx` (+ test), `ui/src/write/outline.ts` (+ test), `ui/src/write/LatexEditor.tsx` (+ test), `ui/src/write/latexLanguage.ts`, `ui/src/write/useOpenFile.ts` (+ test), `ui/src/App.tsx` (+ test), `ui/src/shell/icons.tsx` (`folder`, `file-add`, `upload` from the prototype sprite), locales, CSS, `ui/package.json` + lockfile.

**Interfaces:**
- `outline(text: string): { level: 1 | 2 | 3; title: string; line: number }[]` from `\section`, `\subsection`, `\subsubsection` (starred too; commented lines skipped; title = braces content).
- `ProjectFiles({ tree, open, onToggle(dir), file, dirty: Set<string>, onOpen(path), onNewFile(dir), onNewDir(dir), onUpload(dir), onRename(path, to), onDelete(path), outline, onGoto(line) })`: head tools new file / new folder / upload (into the selected folder, else the root); folders open/closed; the open file pressed; unsaved files with a dot (`•`, `aria-label` "chưa lưu"); each item's actions on hover/focus: Đổi tên (inline input, Enter/Esc) and Xoá (inline question "Xoá {{name}}?" **Xoá** / **Huỷ**). Below: "Dàn ý tệp" with the outline.
- `useOpenFile(api, projectId)`: `{ path, text: AsyncState<string>, dirty, edit(text), save(): Promise<boolean>, open(path): Promise<boolean> /* saves first; false keeps current */, close() }`; `not_text`/`too_large` → `{ status: "failed" }` with the code.
- `LatexEditor({ value, onChange, onSave, gotoLine?: { line, seq } })`: CodeMirror with `latexLanguage` (stex legacy mode + B/W `HighlightStyle`), line numbers, history, search keymap, bracket matching, fold gutter with an `\begin…\end` fold service, line wrapping; Ctrl/Cmd+S → `onSave`. The view is created once per file (keyed by path) so undo history is per file.
- App, write mode: left pane = editor (or the cannot-edit line, or "Chọn một tệp"), right pane = "Biên dịch để xem PDF." placeholder (compile is step 7). Switching projects/files goes through `open`.

- [ ] Tests: `outline` cases; `ProjectFiles` renders folders first and toggles, delete asks then calls `onDelete`, rename on Enter, dot on dirty; `useOpenFile`: switching saves first, a failed save keeps the file, a deleted open file closes without saving, `not_text` shows the line; `LatexEditor` mounts with the text, typing calls `onChange`, Ctrl+S calls `onSave` (jsdom; CodeMirror runs there for these). App: open a project → tree → open a file → edit → Ctrl+S writes. Commit `feat(ui): project files panel and LaTeX editor`.

### Task 6: Docs and full check

- [ ] `architecture.md` §6.1 (`projects`), §6.3a (`projects::new_project`), §6.5 (commands), §6.6 (write mode), §9 (projects folder), §11 (CodeMirror licence); spec §8 step 6 "Done."; full checks; self-review; commit `docs: LaTeX projects and editor`.

## Calls made in this plan, open to correction

- Only **empty** projects in this step; "from a paper" is step 8, "existing folder or .zip" later.
- Engine per project chosen at creation (XeLaTeX default); changing it comes with the compile UI (step 7).
- Images and PDFs in the project are listed but open in the right pane only from step 7 (pdf.js); until then they say they cannot be edited here.
- "Trực quan" (read-only preview) is step 9; the Mã/Trực quan toggle is not shown yet.
