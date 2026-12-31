# LaTeX command suggestions in the editor

Date: 2026-12-31. Size: a small change (short design).

## 1. Intent

When writing LaTeX in Write mode, the user sometimes forgets a command's name. Typing `\` (or a
few letters after it), or pressing Ctrl+Space, should show a list of commands, each with a short
description, so they can recognise the one they want and insert it.

## 2. Goals, non-goals, anti-goals

Goals
- A suggestion list in the LaTeX editor (`ui/src/write/LatexEditor.tsx`) for commands and
  environments, each with a one-line description in Vietnamese and English (i18n).
- Choosing an entry inserts it with its braces, the cursor placed inside; Tab moves to the next
  field. `\begin` / an environment inserts the whole `\begin{x}…\end{x}` frame.
- Commands the project defines itself (`\newcommand`, `\renewcommand`, `\DeclareMathOperator`,
  `\def`) are suggested too.

Non-goals (for now)
- Suggestions inside `\ref{…}`, `\cite{…}`, `\includegraphics{…}`, `\input{…}` (labels, `.bib`
  keys, file paths). Possible later on the same base.
- A complete command database (thousands of package commands), hover documentation, LLM help.

Anti-goals
- The list must not pop up while typing ordinary text: only after `\`, inside `\begin{`, or on
  Ctrl+Space.
- Enter keeps making a new line when no list is open; Esc closes the list.
- Nothing is inserted in a read-only editor (the original's file of a pair).

## 3. Constraints

- New dependency `@codemirror/autocomplete` (MIT, same family as the CodeMirror packages already
  used). Reason goes in the PR description.
- The list follows the three themes: colours only from the tokens in `styles.css`; the kind of
  an entry (command / environment / project command) is shown by a text mark, not by colour.
- Every user-visible string through i18n (`vi`, `en`): descriptions and the kind marks.
- No network, no LLM.

## 4. Approaches

- **A. `@codemirror/autocomplete` + a hand-written list of common commands with descriptions
  (chosen).** Light, fits the existing editor, and the descriptions help recall, which is the
  point. Rare commands are missing.
- B. A large existing command database (thousands of entries). Complete, but almost no
  descriptions, so a long list that is hard to recognise; many such databases are GPL.
- C. A hand-made popup without the package. No gain, much more work.

## 5. Design

- **Data** (`ui/src/write/latexCommands.ts`): about 200–300 entries common in papers: text style,
  sectioning, lists, math (fractions, Greek letters, operators, accents, `amsmath` environments),
  tables, figures, references and citations, spacing. Each entry: name, kind (command or
  environment), the snippet to insert, a group, and an i18n key for its description
  (`write.cmd.<key>` in `vi.json` / `en.json`).
- **Source** (`ui/src/write/latexCompletion.ts`): a completion source for CodeMirror. After `\`
  plus letters it offers commands; inside `\begin{` it offers environment names (and completes
  the matching `\end`). Matching is the package's own fuzzy match (`\tbf` finds `\textbf`).
  Inside math (`mathRanges` in `latexLanguage.ts`) math commands are ranked first.
- **Project commands:** scanned from the open file's text, plus the project's main file (my
  call: that is where the preamble usually is). Shown with the "project" mark and their argument
  count, without a description.
- **Editor:** `autocompletion({ override: [latexCompletion] })` and its keymap added to
  `LatexEditor`; left out when `readOnly`.
- **Look:** the package's popup styled in `styles.css` with the theme tokens, kind mark on the
  left, name, description on the right in the muted ink.

## 6. Tests

- The completion source as a pure function over an `EditorState`: `\` offers commands, `\tex`
  narrows them, `\begin{` offers environments, project `\newcommand` appears, plain text offers
  nothing, a comment offers nothing.
- Every entry has a description key present in both `vi.json` and `en.json`.
- The editor test: read-only editor has no completion.

## 7. Left to the builder

- The exact list of commands and the wording of descriptions.
- How the main file's text is read (existing project read command), and when it is re-read.
