# Editor writing aids: closing pairs, a font size of its own, compile errors on the line

2027-01-01. Items 3, 4 and 5 of the six editor improvements agreed on 2026-12-31 (1, 2 and 6
are done). The user asked to build them without more questions, so the choices below are
the defaults picked from the code; each is small enough to change later.

## 3. Closing pairs and `\end{…}` (`feat/editor-autoclose`)

- `(`, `[`, `{` and `$` insert their closing partner after the cursor (CodeMirror's
  `closeBrackets`). Typing the closing character over one that was inserted steps over it;
  Backspace between an empty pair deletes both. `'` and `"` are not paired: they are
  apostrophes and TeX quotes in prose.
- After a backslash (an odd run of them) the character goes in alone: `\{`, `\$`, `\[`, `\(`
  are escapes or math delimiters, not pairs. After `\\` (a line break) pairing works as usual.
- `$` pairs only where `closeBrackets` pairs quote-like characters: not after a letter or digit.
- **Enter after `\begin{name}`** (optionally followed by `[…]` / `{…}` arguments, nothing but
  spaces after the cursor) that is not closed further down the file (nested ones of the same
  name counted, as the completion already does) inserts an empty, indented line and
  `\end{name}` under it, the cursor on the empty line. `document` and verbatim-like
  environments get no indent. When the environment is already closed, Enter is plain.
- Read-only editors get none of this.

## 4. An editor font size of its own (`feat/editor-font-size`)

- Settings → Trình soạn thảo gets a "Cỡ chữ" select: 11, 12, 13, 13.5 (default, today's
  size), 14, 15, 16, 18, 20 px. Remembered in `localStorage` (`paperz.editorFontSize`), like the
  math preview; a value not in the list falls back to the default.
- Only the LaTeX code editor changes (both panes of a pair); the interface zoom (Ctrl + = / − / 0),
  the visual view and the PDF are untouched. No new shortcut: Ctrl + wheel and Ctrl + = keep
  their meaning.
- Applied as a `--editor-font-size` custom property on the editor's host, read by
  `.latex-editor .cm-editor`; the editor re-measures when it changes.

## 5. Compile errors on the line (`feat/editor-compile-marks`)

- Today the last compile's error lines get a hatched gutter mark, but only when the log names
  the file exactly as the project does. TeX usually writes `./main.tex` (MiKTeX sometimes a
  bare name, Windows paths with `\`), so the marks are often missing. Log file names are now
  matched after taking off `./` and turning `\` into `/`; a bare name matches a file of that
  name when the log gives no folder. Opening a file from the log uses the same clean name.
- The message itself is shown at the end of its line, in the code error colour after a small
  ink square (the log's error shape), cut with an ellipsis when it is long and given in full
  as the element's title. Several errors on one line are joined with " · ".
- Marks and messages follow edits (they move with the text) and are replaced by the next
  compile, as the gutter marks already are. Warnings stay in the log only.

## Tests

Each item: RED tests first (`LatexEditor.test.tsx`, a settings test, a pure test of the file
matching), then the code. `pnpm lint`, `pnpm typecheck`, `pnpm test` before each commit.
