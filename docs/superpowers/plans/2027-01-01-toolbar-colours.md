# The PDF toolbar's colours Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Quiet, shape-marked toggles and a filled Compile button in the PDF toolbar, in all three themes, Read and Write.

**Architecture:** CSS only, in `ui/src/styles.css`, after the existing `.pdf-toolbar` rules (about line 3172). Rule and contrast tests in `ui/src/themes.test.ts`, which already has `rule(selector)` (body of the rule written exactly as `selector {`) and `contrast(theme, fg, bg)` over every theme.

**Tech Stack:** CSS custom properties, Vitest (`pnpm test`).

**Spec:** `docs/superpowers/specs/2027-01-01-toolbar-colours-design.md`

## Global Constraints

- Only the tokens in `styles.css`; no colour literals, no new tokens.
- Every state keeps a shape; none is shown by colour alone.
- No change to the row's contents, order, fold levels or behaviour; top bar, side panel and `.tray` untouched.
- Night is tuned first; black and white keeps its tokens (`keep black and white as it was` stays green).

## Review Focus

- The compile state toggle (`.ibtn.status-mark`) with the log hidden: it must stay in `--ink` (status is one of the three uses of ink), not turn `--muted` with the other icons. Test in Task 1.
- Fit width pressed inside the ⋯ menu, on the menu's `--paper` ground: the bottom bar must still read (ink on paper is already tested at 4.5:1; the same rule covers it because the menu is inside `.pdf-toolbar`).
- Hovering a pressed toggle must not drop its wash or bar: the pressed rule comes after the hover rule and sets both. Test in Task 1 (order in the file).
- Compiling: the dashed outline drawn on the filled ▶ must use `--on-accent`. Test in Task 2.
- Keyboard focus on the filled ▶: the global `:focus-visible` ink outline with 2px offset sits on the chrome, so it stays visible; no change needed, checked by reading.

---

### Task 1: Quiet toggles (Read and Write)

**Files:**
- Modify: `ui/src/styles.css` (`.pdf-toolbar .ibtn[aria-pressed="true"]`, `.pdf-toolbar .ibtn:disabled` at about 3172–3179; `.pdf-zoom .zbtn[aria-pressed="true"]` at about 2649)
- Test: `ui/src/themes.test.ts` (new `describe("the PDF toolbar's colours")`)

**Interfaces:** none across tasks.

- [ ] **Step 1: Write the failing tests** in `themes.test.ts`:

```ts
describe("the PDF toolbar's colours", () => {
  it("draws its icons muted, ink on hover or while a menu is open", () => {
    expect(rule(".pdf-toolbar .ibtn")).toContain("color: var(--muted);");
    expect(rule('.pdf-toolbar .ibtn[aria-expanded="true"]')).toContain("color: var(--ink);");
  });

  it("keeps the compile state in ink", () => {
    expect(rule(".pdf-toolbar .ibtn.status-mark")).toContain("color: var(--ink);");
  });

  it("marks a pressed toggle with a wash and a bar under it, not an ink block", () => {
    const pressed = rule('.pdf-zoom .zbtn[aria-pressed="true"]'); // last selector of the shared rule
    expect(pressed).toContain("background: var(--wash-strong);");
    expect(pressed).toMatch(/box-shadow: inset 0 -2px 0 var\(--ink\);/);
    expect(pressed).not.toContain("background: var(--ink)");
  });

  it("puts the pressed rule after the hover rule, so hovering keeps it", () => {
    expect(css.indexOf('\n.pdf-zoom .zbtn[aria-pressed="true"] {')).toBeGreaterThan(
      css.indexOf("\n.pdf-toolbar .ibtn:hover"),
    );
  });

  it("dims a disabled button to half", () => {
    expect(rule(".pdf-toolbar .ibtn:disabled")).toContain("opacity: 0.5;");
  });
});
```

- [ ] **Step 2: Run them and see them fail**

Run: `cd ui && pnpm vitest run src/themes.test.ts`
Expected: the five new tests FAIL (no such rules / ink background / 0.35).

- [ ] **Step 3: Write the rules in `styles.css`**, replacing the old pressed rules:
  - `.pdf-toolbar .ibtn { color: var(--muted); }`
  - `.pdf-toolbar .ibtn:hover,` / `.pdf-toolbar .ibtn[aria-expanded="true"] { color: var(--ink); }`
  - `.pdf-toolbar .ibtn.status-mark { color: var(--ink); }`
  - one shared rule `.pdf-toolbar .ibtn[aria-pressed="true"],` / `.pdf-zoom .zbtn[aria-pressed="true"]` with `background: var(--wash-strong); color: var(--ink); box-shadow: inset 0 -2px 0 var(--ink);`, written after the hover rule; delete the old `.pdf-zoom .zbtn[aria-pressed="true"]` rule at about 2649.
  - `.pdf-toolbar .ibtn:disabled { opacity: 0.5; }`
  - A comment above the block: toggles are quiet (wash and a bar under them, as the top bar's), ink only for status and the one filled action.

- [ ] **Step 4: Run the tests and see them pass**

Run: `cd ui && pnpm vitest run src/themes.test.ts`
Expected: PASS, the existing theme tests included.

- [ ] **Step 5: Commit**

```bash
git add ui/src/styles.css ui/src/themes.test.ts
git commit -m "feat(ui): the PDF toolbar's toggles are quiet: muted icons, a wash and a bar under a pressed one"
```

### Task 2: Compile is the filled action

**Files:**
- Modify: `ui/src/styles.css` (new `.pdf-toolbar .compile-btn` rules after Task 1's block; `.compile-btn[aria-busy="true"]` at about 2592)
- Modify: `architecture.md` (the "Look" bullet, about line 334)
- Test: `ui/src/themes.test.ts`

**Interfaces:** consumes Task 1's `.pdf-toolbar .ibtn` / `:hover` rules (the compile rules must come after them to win at equal specificity).

- [ ] **Step 1: Write the failing tests** in the same `describe`, plus two contrast pairs:

```ts
it("fills Compile with the accent, the one filled control of the row", () => {
  const compile = rule(".pdf-toolbar .compile-btn");
  expect(compile).toContain("background: var(--accent);");
  expect(compile).toContain("color: var(--on-accent);");
  expect(rule(".pdf-toolbar .compile-btn:hover")).toContain("background: var(--accent-hover);");
  expect(css.indexOf("\n.pdf-toolbar .compile-btn:hover {")).toBeGreaterThan(
    css.indexOf("\n.pdf-toolbar .ibtn:hover"),
  );
});

it("draws the compiling outline so it shows on the fill", () => {
  expect(rule('.compile-btn[aria-busy="true"]')).toContain("var(--on-accent)");
});
```

In the `describe.each(... "theme %s")` block add `["on-accent", "accent-hover"]` to the 4.5:1 list and `["accent", "chrome"]` to the 3:1 list.

- [ ] **Step 2: Run them and see them fail**

Run: `cd ui && pnpm vitest run src/themes.test.ts`
Expected: the two rule tests FAIL; the contrast pairs pass already (they guard the tokens).

- [ ] **Step 3: Write the rules**: `.pdf-toolbar .compile-btn` (`--accent` ground, `--on-accent` glyph) and `.pdf-toolbar .compile-btn:hover` (`--accent-hover`), after Task 1's block; the busy outline becomes `1.5px dashed var(--on-accent)`. In `architecture.md`'s Look bullet add one sentence: in the PDF toolbar, toggles are a wash with a bar under them and Compile is the one control filled with the accent.

- [ ] **Step 4: Run the tests and see them pass**

Run: `cd ui && pnpm vitest run src/themes.test.ts`
Expected: PASS.

- [ ] **Step 5: Full UI checks**

Run: `cd ui && pnpm lint && pnpm typecheck && pnpm test`
Expected: all clean; test count 905 + the new ones, all passing.

- [ ] **Step 6: Commit**

```bash
git add ui/src/styles.css ui/src/themes.test.ts architecture.md
git commit -m "feat(ui): Compile is the one filled control of the PDF toolbar, in the theme's accent"
```
