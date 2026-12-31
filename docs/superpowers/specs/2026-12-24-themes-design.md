# Themes: Black and white, Ivory paper, Night

Status: proposed (2026-12-24), for the user's approval. Last item of 0.1.3.

## Intent

The user dropped the black-and-white-only rule (2026-12-24) and asked for three themes in all, the current black and white staying the default. Two new ones, chosen by Claude after looking at reading apps (Kindle, Apple Books, Zotero: light, sepia, dark) and editor themes (Nord, Solarized, GitHub Dark Dimmed, Catppuccin): a warm paper theme for reading translations for a long time, and a dark one for working in the evening. Screenshots of the app for the README follow once they are in.

## Goals

- **Đen trắng / Black and white** (default): the look of today, unchanged pixel for pixel.
- **Giấy ngà / Ivory paper**: paper `#f5eedf`, chrome `#ebe2cf`, ink `#3a2e22`, secondary text `#6b5c48`, lines `#d9cbb2`, one accent `#8a5a2b` (warm brown) for the main action of a screen.
- **Đêm / Night**, after the Nord palette (MIT): paper `#2e3440`, chrome `#272c36`, ink `#e5e9f0`, secondary text `#a3acbb`, lines `#3b4252`, accent `#88c0d0` (frost blue).
- Picked in Settings, applied at once, remembered between runs (like the language and the interface zoom).
- PDF pages stay as printed, white, in every theme (user, 2026-12-24: option a); only the chrome around them follows the theme.

## Non-goals

- Following the system's light/dark setting (can come later).
- Themes for the exported PDF or the LaTeX output: themes are only the app's screen.
- More themes, or user-made ones.

## Anti-goals

- Status shown by colour alone. Status keeps its shapes (rings, discs, outlines, dashed boxes), so every theme reads the same for colour-blind users.
- Text that fails contrast: body text at least 4.5:1 on its ground, lines of fields and buttons at least 3:1, in every theme.
- Black and white looking any different from today.

## Constraints

- `src/components/ui/` (affectUI) is not edited; it is themed through the `--aui-*` tokens, which follow the theme's tokens.
- Every string through i18n (`vi`, `en`).
- No new dependency.
- The `prefers-contrast: more` rules keep working in each theme.

## Approaches

1. **CSS custom properties per theme (picked).** The tokens at the top of `styles.css` become the only colours; the about 20 greys still written out in the file are turned into tokens. Each theme is a `:root[data-theme="ivory"]` / `[data-theme="night"]` block overriding them; the app sets `data-theme` on `<html>`. Cheap, one place to read, no repaint cost.
2. A theme object in TypeScript applied as inline styles: duplicates what CSS does, and the affectUI items read CSS tokens anyway.
3. Separate stylesheets per theme: three copies of 2,700 lines to keep in step.

## Decided

- Three themes, black and white the default (user).
- The rule "black and white only" goes from `AGENTS.md`, the UI spec and the header of `styles.css`; "status by shape, never by colour alone" stays (Claude's call, see anti-goals).
- The two new themes and their colours above (Claude's call, open to the user's change after trying them).
- PDF pages untouched: no tint, dimming or inversion (user).
- 2026-12-31 (user): LaTeX code in the editor and paper code blocks are coloured in every theme,
  Black and white included (`2026-12-31-code-colours-design.md`); the rest of Black and white
  stays as it was.

## Left to the builder

- Token names for the new ones (scrollbar, selection, the editor's highlight greys, shadows, the dotted and hatched marks).
- Where the picker sits in Settings (beside the language and zoom is the obvious place) and its control (the affectUI segmented control).
- The CodeMirror highlight style and KaTeX colour in Night.
- A check that each theme's pairs meet the contrast targets (a unit test over the token values is enough).
