# The PDF toolbar's colours: quiet toggles, one main action

Date: 2027-01-01. Status: approved direction (A), both modes.

## Intent

The toolbar above the editor (and above the PDF, in Read and in Write) is laid out as the
user wants it. Its colours are not. Three things pull the eye the wrong way:

- A pressed toggle is a solid ink square. Two or three are pressed most of the time (the
  compile state, which shows the log; linked scrolling; fit width). In Night each one is a
  bright white block, 11.5:1 against the bar: the neon look the user does not want.
- Compile (▶), the main action of the row, looks like every other icon. The log toggle draws
  more attention than it.
- The top bar's toggles are soft (a wash, muted icons turning ink). The toolbar right under
  it uses another language (ink icons, solid pressed squares).

## Goals

- Pressed toggles read as "on" by shape, quietly, in the same language as the top bar.
- ▶ is the one filled control of the row, in `--accent`.
- Tuned in Night first, then checked in black and white and in Ivory.

## Non-goals and anti-goals

- No change to what the row holds, its order, its fold levels or its behaviour.
- No new colour literals: only the tokens in `styles.css`. No new tokens unless a rule cannot be
  written without one.
- A state shown only by a change of colour would be a failure: every state keeps a shape.
- The top bar, the side panel and the segmented view switch (`.tray`, already soft) stay as they
  are.

## Approaches

- **A, chosen:** quiet toggles, one loud action, the bar's ground stays `--chrome`.
- B: as A, with the bar on `--paper` so it joins the editor. Rejected: the grey ground is what
  makes the row read as a toolbar.
- Only soften the pressed style. Rejected: ▶ would still not stand out.

Scope: Read mode's PDF toolbar shares the component and the CSS, and has the same solid pressed
squares. The user chose to change both modes. Read has no ▶, so only the icons and the pressed
style change there.

## Design

All in `ui/src/styles.css`.

1. **Icons:** `.pdf-toolbar .ibtn` is `--muted`; on hover, when pressed and when its menu is open
   (`aria-expanded="true"`), `--ink`. Hover keeps the `--wash` ground.
2. **Pressed:** `.pdf-toolbar .ibtn[aria-pressed="true"]` and `.pdf-zoom .zbtn[aria-pressed="true"]`
   get a `--wash-strong` ground, `--ink` glyph, and a 2px `--ink` bar along the bottom edge
   (inset box-shadow). The bar carries the state: the wash alone is about 1.3:1, the bar at least
   3:1 against the bar's ground in every theme. The status toggle uses the same style; its icon
   keeps telling the compile state by shape, and stays `--ink` when not pressed (status is one of
   the uses of ink), unlike the other, muted icons.
3. **Compile:** `.compile-btn` is filled, `--accent` ground and `--on-accent` glyph, `--accent-hover`
   on hover. The ▾ beside it stays a quiet icon. Compiling keeps its dashed outline, drawn in
   `--on-accent` so it shows on the fill.
4. **Disabled:** `.pdf-toolbar .ibtn:disabled` goes from 0.35 to 0.5 opacity (Ivory was 1.9:1).
5. File chip, unsaved dot, zoom value, tray: unchanged.

## Checks

Rule tests in the style of `themes.test.ts` / `quickOpenStyles.test.ts`: the pressed rule has no
ink ground and has the bottom bar; `.compile-btn` uses the accent tokens; in each theme the ink bar
is at least 3:1 on `--chrome` and `--on-accent` is at least 4.5:1 on `--accent`.

## Left to the builder

The bar's exact thickness and corner treatment, and whether a pressed toggle's hover darkens the
wash, as long as the rules above hold.
