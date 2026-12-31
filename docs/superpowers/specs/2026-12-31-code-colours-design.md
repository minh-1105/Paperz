# Code colours in the LaTeX editor

Date: 2026-12-31. Size: a small change (short design).

## 1. Intent

In the LaTeX editor, commands and functions have the same ink as the prose around them, so the
eye has to pick them out itself and tires after a while (user). Each kind of code gets a colour
of its own, as in VS Code (user's pick), in all three themes, Black and white included (user,
approach A). The user mostly writes in a dark theme (read as Night).

## 2. Goals, non-goals, anti-goals

Goals
- In the editor, a colour per kind of token the stex mode gives: command (`\textbf`, also inside
  math), argument (environment names, `\label`/`\ref`/`\cite` keys, package names), math
  delimiter (`$`, `\[`, `\(`), math letters, number, bracket (`{}`, `[]`, `()`), comment, error.
  Prose keeps the ink.
- One palette per theme: Black and white after VS Code Light+, toned down; Ivory paper warm and
  muted; Night from the Nord palette (MIT) the theme already follows.
- Paper code blocks in the reader (`.code`) and in the Visual view (`.visual-block pre`) get the
  code colour too, so code stands apart from prose wherever it shows (my call).

Non-goals
- Changing the rest of the interface in any theme.
- A setting to turn the colours off, or user palettes.
- Highlighting by language inside paper code blocks (they get one code colour, not a tokenizer).

Anti-goals
- A loud screen: no saturated primaries; colours are toned so a long session does not tire.
- Code that fails contrast: every code colour at least 4.5:1 on the paper, the active line and
  the math ground, in every theme.

## 3. Constraints

- Colours only through tokens in `styles.css` (`--code-*`), set per theme; the `HighlightStyle`
  in `latexLanguage.ts` reads them with `var(…)`.
- `themes.test.ts` checks every new token on `paper`, `editor-line` and `editor-math`.
- The themes spec's "Black and white unchanged" holds for the interface; in the editor and code
  blocks it gives way to the user's approach A. That spec gets a line saying so.
- `prefers-contrast: more` keeps working (the code tokens are already at 4.5:1; nothing extra).
- No new dependency.

## 4. Approaches

- **VS Code style: a colour per token kind (chosen by the user).** Most separation.
- A few hues (3–4: commands, arguments, math, comments). Calmer, fewer kinds told apart.
- Colour on commands only. Smallest change; math and keys still blend in.

## 5. Design

- **Tokens** (per theme block): `--code-command`, `--code-argument`, `--code-math-delim`,
  `--code-math`, `--code-number`, `--code-bracket`, `--code-error`, `--code-text` (paper code
  blocks); the comment keeps `--editor-comment`, recoloured.
- **Starting palettes** (adjusted until the contrast test passes, hues kept):

  | Token | Black and white | Ivory paper | Night (Nord) |
  |---|---|---|---|
  | command | blue `#1a4fa0` | blue `#2b5d8a` | frost `#88c0d0` |
  | argument | red-brown `#a31515` | rust `#8a3b12` | green `#a3be8c` |
  | math-delim | purple `#8b1fa9` | plum `#7a3e8a` | purple `#c39ac0` |
  | math | teal `#0d6660` | teal `#1f6a64` | teal `#8fbcbb` |
  | number | brown `#8a5300` | olive `#6a6300` | orange `#e0a084` |
  | bracket | olive gold `#6e5b00` | brown `#7a5a00` | yellow `#ebcb8b` |
  | comment | green `#2a6f2e`, italic | `#6b5c48`, italic | grey `#a3acbb`, italic |
  | error | red `#b3261e`, wavy underline | `#a52a1a`, wavy underline | `#e0868e`, wavy underline |
  | code text | `#1a4f72` | `#2f5560` | `#d8dee9` |

- **Tuned values** (2026-12-31, user asked): the table's starting values left some pairs hard to
  tell apart (Black and white argument and error at CIEDE2000 4.2, Night command and math 6.9).
  The values in `styles.css` keep each hue family (Night's frost commands, Ivory's muted
  comment) and put every two code colours, and each against the ink, at CIEDE2000 15 or more;
  `themes.test.ts` checks it, and code text on the reader's hovered row at 4.5:1.
- **Shapes:** commands no longer bold and environment names no longer underlined, since colour
  now tells them apart (my call: bold plus colour everywhere reads heavy). Comments stay italic;
  errors keep the wavy underline.
- **Night's grounds** (active line, selection, math ground) are checked against the new colours
  by the test; adjusted only if a colour cannot pass otherwise.

## 6. Tests

- `themes.test.ts`: each `--code-*` and `--editor-comment` at 4.5:1 or more on `paper`,
  `editor-line` and `editor-math`, in all three themes; the existing "black and white as it was"
  check still passes (interface tokens unchanged).
- `latexLanguage.test.ts`: the highlight style gives `\textbf` the command class and `itemize`
  in `\begin{itemize}` the argument class (the classes map to the tokens).

## 7. Left to the builder

- The exact hex values within each hue, as the contrast test allows.
