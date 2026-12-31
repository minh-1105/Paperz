# Code colours Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Each kind of LaTeX token in the editor gets its own colour (VS Code style) in all three themes, and paper code blocks get a code colour.

**Architecture:** New `--code-*` tokens in each theme block of `ui/src/styles.css`; the `HighlightStyle` in `ui/src/write/latexLanguage.ts` reads them through `var(…)`; `themes.test.ts` checks their contrast.

**Tech Stack:** CSS custom properties, CodeMirror 6 `HighlightStyle` / `@lezer/highlight` tags, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-31-code-colours-design.md`

## Global Constraints

- Colours only through tokens in `styles.css`; none written in components or in the highlight style.
- Every code colour at least 4.5:1 on `paper`, `editor-line` and `editor-math`, in every theme.
- Interface tokens of Black and white unchanged (`themes.test.ts` "keep black and white as it was").
- Hues as in the spec's table; hex values may move only as far as the contrast test needs.
- No new dependency.

## Review Focus

- Selected text (on `--editor-selection`) in Night stays legible: no colour at less than 3:1 there. Test in Task 1.
- `prefers-contrast: more` (ink `#000`): code colours still pass on its paper; tokens are not overridden there, so the Task 1 test on the base block covers it.
- A command inside math (`$\frac{a}{b}$`) gets the command colour on the math ground. Test in Task 1.

---

### Task 1: Editor colours

**Files:**
- Modify: `ui/src/styles.css` (`:root`, `[data-theme="ivory"]`, `[data-theme="night"]` blocks: add tokens, recolour `--editor-comment` in Black and white only as the spec's table says)
- Modify: `ui/src/write/latexLanguage.ts` (`style`, exported as `latexHighlight`)
- Test: `ui/src/themes.test.ts`, `ui/src/write/latexLanguage.test.ts`

**Interfaces:**
- Produces: tokens `--code-command`, `--code-argument`, `--code-math-delim`, `--code-math`, `--code-number`, `--code-bracket`, `--code-error`, `--code-text`; `export const latexHighlight: HighlightStyle`.
- Tag → token: `tags.tagName` → command; `tags.atom` → argument; `tags.keyword` → math-delim; `tags.special(tags.variableName)` → math; `tags.number` → number; `tags.bracket` → bracket; `tags.comment` → `--editor-comment` + italic; `tags.invalid` → error + wavy underline. No `fontWeight`, no underline on atoms.

- [ ] **Step 1: Write the failing tests**

```ts
// themes.test.ts, inside describe.each(themes)
it.each(CODE.flatMap((fg) => ["paper", "editor-line", "editor-math"].map((bg) => [fg, bg])))(
  "%s on %s reads at 4.5:1 or more", ...)   // CODE = the 8 --code-* names + "editor-comment"
it.each(CODE.map((fg) => [fg]))("%s stays legible when selected (3:1 on editor-selection)", ...)
// latexLanguage.test.ts
it("colours each kind of token by its own class", ...)  // highlightTree over "\\begin{itemize} $\\frac{x}{2}$ % c": the class of "\\begin" and "\\frac" is the same (command), "itemize" another, "x" another, "2" another, "%" another, "{" another; 6 distinct classes
it("reads every colour from a token", ...)              // latexHighlight.module?.getRules() contains "var(--code-command)", "var(--code-argument)", ... and no "#"
```

- [ ] **Step 2: Run** — `cd ui && pnpm vitest run src/themes.test.ts src/write/latexLanguage.test.ts` — Expected: FAIL (`--code-command is not a hex colour`, `latexHighlight` not exported).
- [ ] **Step 3: Implement** the tokens (starting values from the spec's table) and the style; adjust hex values within their hue until Step 4 passes.
- [ ] **Step 4: Run** — same command — Expected: PASS.
- [ ] **Step 5: Commit** — `git commit -m "feat(ui): a colour per kind of LaTeX token in every theme"`

### Task 2: Code blocks and documents

**Files:**
- Modify: `ui/src/styles.css` (`.code`, `.visual-block pre`: `color: var(--code-text)`; `.code`'s left rule stays `--ink`)
- Modify: `docs/superpowers/specs/2026-12-24-themes-design.md` (one line under Decided: the editor and code blocks are coloured in every theme, 2026-12-31, user)
- Modify: `architecture.md` (the editor line: highlight in colour per theme; code blocks in the code colour)
- Test: `ui/src/themes.test.ts`

- [ ] **Step 1: Write the failing test** — `it("shows paper code in the code colour", ...)`: the `.code {` and `.visual-block pre {` rule bodies in `styles.css` contain `color: var(--code-text)`.
- [ ] **Step 2: Run** — `cd ui && pnpm vitest run src/themes.test.ts` — Expected: FAIL.
- [ ] **Step 3: Implement** the two rules and the two document lines.
- [ ] **Step 4: Run** — `cd ui && pnpm lint && pnpm typecheck && pnpm test` — Expected: all pass.
- [ ] **Step 5: Commit** — `git commit -m "feat(ui): paper code blocks in the code colour"`
