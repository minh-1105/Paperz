# Suggestions inside braces, and a math preview, in the LaTeX editor

Date: 2026-12-31. Status: approved by the maintainer ("thêm nút tắt hẳn đi. Rồi tiến hành build").

Two of the six editor improvements agreed on 2026-12-31 (items 1 and 2), plus most of item 6.

## Why

The maintainer writes papers in the Write editor and forgets names: which label a figure got,
the key of a reference, the path of an image. They also cannot see a formula until they
compile. Both slow writing down.

## Goals

1. **Suggestions inside braces.**
   - `\ref{`, `\eqref{`, `\autoref{`, `\cref{`, `\Cref{`, `\pageref{`, `\nameref{`: the labels
     (`\label{…}`) of every project `.tex` file, each with the file it is in.
   - `\cite{`, `\citep{`, `\citet{`, `\citealp{`, `\citeauthor{`, `\citeyear{`, `\nocite{`,
     `\parencite{`, `\textcite{`, `\autocite{`: the keys of every project `.bib` file
     (`@type{key,`, `@comment`/`@string`/`@preamble` skipped), each with its title. After a
     comma the list opens again for the next key; an optional `[…]` before the braces is fine.
   - `\includegraphics[…]{`: the images of the project tree (`.png .jpg .jpeg .pdf .eps .svg`),
     as paths from the project folder.
   - `\input{`, `\include{`, `\subfile{`: the project's `.tex` files (my call: the same
     machinery, and the maintainer forgets those paths too). `\include` gets the path without
     `.tex`, as LaTeX wants; `\input` the path as it is.
   - The open file's own labels come from the text being typed; other files as last read.
2. **Commands of every project file** (most of item 6): the `\newcommand`s etc. of all project
   `.tex` files are suggested, not only the main file's.
3. **Math preview.** While the cursor is inside math (`$…$`, `$$…$$`, `\[…\]`, `\(…\)`, a math
   environment: the ranges `mathRanges` already finds), a small box above the line shows the
   formula drawn by KaTeX. Above, so it never covers the suggestion list below the cursor.
   - Colours from theme tokens; a KaTeX error shows its message as plain text, not red.
   - Esc hides it until the cursor leaves that math.
   - **Turning it off for good** (maintainer's request): a "Tắt xem trước" button in the box,
     and an Editor section in Settings with a checkbox to turn it back on. Kept in
     `localStorage` (`paperz.mathPreview`, on by default), applied at once to an open editor.
   - Environments: the body is drawn as `display` math; `align`, `gather`, `multline` and
     their starred forms are wrapped in KaTeX's own `aligned`/`gathered` so they render.

## Non-goals

- `\graphicspath`, `.bib` files outside the project, labels in files the project does not hold.
- Reading the original's read-only files of a paired folder (they would duplicate every label).
- Showing the image itself in the list.

## Anti-goals

- The editor must not lag: project files are read when the open file or the tree changes, never
  on each keystroke; parsing is cached by text.
- No colour-only status; no hard-coded strings (vi/en through i18n).

## Approaches

1. **Read every project `.tex`/`.bib` file (chosen).** One read per open-file or tree change,
   capped (files over 1 MB skipped, at most 200 files). Covers labels anywhere and gives item 6
   for free.
2. Follow `\input`/`\include` from the main file. Misses `.bib` files and labels in files not
   included yet; more code for less.
3. A Rust command that scans the project. Faster on huge projects, but new IPC and schema for
   something the existing `readProjectFile` does.

Preview: a CodeMirror tooltip from a state field (`showTooltip`), drawn with the KaTeX already
used by `richText.tsx`. A side panel would take room the maintainer uses for the PDF.

## Shape

- `EditorPane` gets the project tree (`knownTree` from `App.tsx`) and replaces `useMainText`
  with `useProjectSources`: `{ texts: {path, text}[], images: string[], texFiles: string[] }`,
  the open file left out of `texts`.
- `LatexEditor` passes `project: () => ProjectSources` to the completion source (instead of
  `otherText`).
- `latexCompletion.ts` gets an argument context ahead of the command context: the word before
  the cursor matches `\name[opt]{a, b, part` with the cursor in the last part.
- `mathPreview.ts`: the state field, tooltip, Esc key, the off switch through a `Compartment`.
- `ui/src/write/mathPreviewSetting.ts`: the stored on/off, a `useSyncExternalStore` hook.
- `settings/EditorSection.tsx`: the checkbox.

## Left to the builder

Exact regexes, the cache shape, tooltip markup and CSS within the existing tokens.
