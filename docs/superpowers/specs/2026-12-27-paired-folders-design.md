# Paired folders and the .tex outline pane: design

Date: 2026-12-27. Status: approved by the maintainer (2026-12-27), with the calls marked *Decided in review* and *Builder's call* as written. Release: 0.1.5, with the PDF links and the two fixes, if it is ready.

## Intent

The maintainer finds getting files into PaperZ the hard part; reading, translating, editing and compiling stay as they are. Their own work keeps an English document and its Vietnamese translation as two LaTeX folders side by side, each a `.tex` with the PDF built from it:

```
LLM_Foundations/
  EN/  llm_foundations_full_en.tex  llm_foundations_full_en.pdf
  VI/  llm_foundations_full_vi.tex  llm_foundations_full_vi.pdf
```

They want to open such a folder in one step, see the English beside the Vietnamese, edit the Vietnamese, and have saving write back into the same folder. They also want the outline of the `.tex` being edited in a small pane they can resize, as in Overleaf, because the current one shares a scrolling list with the files and has no room (their Vietnamese file has 5 `\part`, 50 `\section`, 300 `\subsection`, 8 `\subsubsection`, 27 `\paragraph`).

## Goals

1. **Open a folder.** Choose a folder; PaperZ finds the original (English) and the translation (Vietnamese) main `.tex` files in it and opens them as one project.
2. **Use the PDFs that are there.** A PDF built from a `.tex` (same name, beside it) is shown at once, without compiling, when the user keeps that option on.
3. **Edit the translation, read the original.** The Vietnamese `.tex` is edited in place; the English side is read only.
4. **Save into that folder.** Saving writes the Vietnamese `.tex`, and saving the PDF writes the Vietnamese PDF, in the Vietnamese folder, over the files that were there.
5. **Link by section.** Clicking a heading in the Vietnamese outline moves the English PDF to the matching section.
6. **Outline pane.** In the Files panel, the outline of the open `.tex` is its own pane below the file tree, with a drag handle between them, like Overleaf's "File outline".

## Non-goals

- Linking paragraph by paragraph (the maintainer chose section level).
- Having PaperZ write a translation from the English folder (import option "b"); only pairs that already exist are opened.
- The Library's lists, the Read mode and the translation agents: unchanged. A pair project is an ordinary folder project with an original attached.
- `mcp-server`: unchanged.

## Anti-goals (a failure even if it works)

- Writing anything into the English folder, ever.
- Leaving build leftovers (`.aux`, `.log`, `.synctex.gz`…) in the user's folders.
- Replacing the user's Vietnamese PDF with a failed or partial build.
- Opening a pair the wrong way round (English as the translation) without the user seeing it before anything is written.

## Constraints

- Builds on what exists: folder projects (0.1.4: `paperz_pipeline::projects::open_tex_file`, `Projects::open_folder`, `ProjectMeta::folder`; files stay in the user's folder, build output in the project's `.paperz/build` in the library), the PDF pane's original / translated / side-by-side views (`ProjectMeta::original_pdf`, `PdfPane`), PDF outline and links from pdf.js (`ui/src/write/pdfjs.ts`, `feat/pdf-links`), the `.tex` outline helper (`ui/src/write/outline.ts`), `ResizeHandle` (vertical only today), main-file detection (`root_file_in`, `is_root_file`) and engine detection (`engine_of`).
- Rules of `AGENTS.md`: Tauri commands thin, logic in `paperz-pipeline`/`paperz-core`; Rust types reaching the UI generated through `gen-schema` and `pnpm gen-types`; every user-visible string in `vi` and `en`; colours from tokens only; no network.
- `ProjectMeta` is stored in each project's `.paperz/project.json`: new fields must read old files (serde defaults) and old app versions must not break on new files more than they already would.

## Approaches

Three were considered; the maintainer picked **A**.

- **A. Extend the folder project (picked).** The Vietnamese folder is a folder project as today, with an "original" attached: the English main `.tex` and its PDF. Everything that exists (editor, compile, SyncTeX, side-by-side PDFs) is reused; section linking reads both outlines. Least new code and risk.
- **B. A new "pair" kind of project** holding two linked projects. Cleaner as a concept, but most of what A reuses would be rebuilt, and the Library, Ctrl+P and Save would need a new kind of item.
- **C. Import the pair as a Library paper** (English as the paper, Vietnamese as its translation). Gives the Read mode, but needs paragraph-level alignment of two hand-written files, which the maintainer did not choose. Dropped.

## Design

### 1. Opening a folder

- A new action **Open folder…** beside the existing **Open .tex file…** (the folder button on the Library's Projects heading and the blank Write screen offer both; a folder picker from the Tauri dialog).
- PaperZ looks for main `.tex` files (`is_root_file`) in the chosen folder and in its direct subfolders (one level). *Builder's call:* how deep to look beyond one level, and how many candidates to list before giving up.
- It proposes which is the original and which the translation:
  1. by name: a folder or file name that is or ends with `en`/`vi` (`EN/`, `vi/`, `x_en.tex`, `x-vi.tex`, case ignored);
  2. otherwise by text: the file with Vietnamese letters (`ă â đ ê ô ơ ư` and the tone marks) in its body is the translation;
  3. otherwise it asks.
- A small confirm step shows the two files, labelled **Bản gốc** and **Bản dịch**, with a swap button and the option **Dùng PDF có sẵn** (on by default, shown only when at least one side has a PDF beside its `.tex`). Nothing is created until the user confirms.
- With one main `.tex` only, the folder opens as an ordinary folder project, as **Open .tex file…** does today (no confirm step).
- With more than two, the user picks the translation and the original from the list.
- The project is the translation's folder (`ProjectMeta::folder`, its main file, its engine by `engine_of`), plus the original (below). Opening the same translation folder again gives the same project, with the original updated.
- *Decided in review:* a pair project is **named after the folder the user chose** (`LLM_Foundations`), not the translation's folder (`VI`, which every pair of this layout would share); `open_folder` takes the name from its caller. Opening the same translation folder again keeps the project's name.

### 2. The original attached to a project

- `ProjectMeta` gains an optional original on disk: the English main `.tex` (absolute path) and its PDF (absolute path, if any), and the **Dùng PDF có sẵn** choice, kept as a project setting. Read only: PaperZ never writes into the original's folder.
- *Decided in review:* the original may live inside the translation's folder (`x_en.tex` beside `x_vi.tex`, or `paper/en/` inside `paper/`). Then the original's files are inside the project, and every write path of folder projects (`Projects::write_text`, `rename`, `delete`, `import_file`, and saving the PDF) must refuse them in `paperz-core`, not only in the UI: the original's main `.tex` and its PDF, and when the original has a folder of its own inside the project, everything under that folder. The file tree and editor show those files as read only. Tests cover each write command. *Builder's call:* whether this is a new variant of `OriginalPdf` or a separate field; either way old `project.json` files read as before.
- The PDF pane's **original** view shows the original's PDF. If the original has no PDF (or the option was off), the original is compiled into a lasting area of the project in the library (for example `.paperz/original/`, kept with its `.synctex.gz` for §4; `paperz_pipeline::original` today deletes its work folder, so this is a separate area), never in its folder; if that compile fails, the original view says so and the rest works.
- *Decided in review:* the original follows later changes, it is not a snapshot. Each time the project opens or the original view is shown, the original's files are checked again (modification time and size): a newer PDF in the original's folder is read again; with a PaperZ build, an original `.tex` (or a file it inputs) newer than that build makes the original compile again in the background, and a **Biên dịch lại bản gốc** action does it on request. The outline matching of §4 always uses the original `.tex` as it is now.
- If the original's files move or disappear, the project still opens; the original view says the file is missing and offers to choose it again.

### 3. The translation, the existing PDF and saving

- The editor edits the translation's files in place, as folder projects do today (Ctrl+S writes the `.tex`).
- With **Dùng PDF có sẵn**, the translation's own PDF (beside its main `.tex`) is shown in the PDF pane until the first compile; after a compile the pane shows the build, as today.
- **Saving the PDF** writes the latest successful build to the translation's folder as `<main>.pdf`, replacing the file there, without a save dialog. It is offered only when the last compile succeeded (status `ok`, PDF present). The existing **Lưu** choices (PDF elsewhere, PDF + sources `.zip`) stay in the menu.
- Build leftovers stay in `.paperz/build` in the library, as today.
- *Builder's call:* whether a successful compile also updates `<main>.pdf` by itself. The default in this design is no: the folder's PDF changes only when the user saves it.

### 4. Section linking

- The original's `.tex` is read for its outline the same way as the translation's (§5). The two outlines are matched:
  1. headings with the same `\label{…}` match;
  2. the rest are matched in order within the same level, between matched neighbours;
  3. a heading with no counterpart is left unmatched.
- Clicking a heading in the translation's outline moves the editor to it (as today) and, when the original view is shown (alone or side by side), moves the original's PDF to the matched heading:
  - by the original PDF's bookmarks (hyperref writes one per numbered heading): the matched heading's title in the original `.tex` is compared with the bookmark titles (whitespace, case and TeX markup ignored), taking the next one in order when titles repeat;
  - otherwise by SyncTeX, if the original's PDF has a `.synctex.gz` beside it or was compiled by PaperZ;
  - otherwise no move, and a short note says the section could not be found in the original.
- *Builder's call:* whether the original PDF also follows the editor's cursor as it moves between sections. Not required; if built, it must be easy to turn off.

### 5. The outline pane

- The Files panel becomes two panes stacked: the file tree above, **Outline** below, with a horizontal drag handle between them (`ResizeHandle` gains a horizontal orientation, keyboard ↑/↓). The split is remembered across sessions; each pane scrolls on its own; the outline pane can be collapsed to its title row.
- The outline lists the open `.tex` file's `\part`, `\chapter`, `\section`, `\subsection`, `\subsubsection` and `\paragraph` (starred too), indented by level, updated as the file is edited; headings in comments are left out (extend `outline.ts`).
- A heading with children can be folded. The heading the editor's cursor is in is marked (by shape, not colour alone).
- Clicking a heading moves the editor to its line, as today.
- It works for every project, paired or not. It shows the open file only, as Overleaf does; headings in `\input` files show when that file is open.

### 6. Where it shows

- A paired project is listed with the other projects (Library, Ctrl+P), named after the translation's folder, with a mark that it has an original. *Builder's call:* the exact mark and wording.

## Left to the builder

The calls marked *Builder's call* above; data structure and command names; tests (Rust: detection, pairing by name and by text, read-only original, save target, outline matching; UI: outline pane, folding, resize persistence, confirm step); `architecture.md` and `AGENTS.md` updates in the same change.
