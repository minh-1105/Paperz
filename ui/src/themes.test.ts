import { describe, expect, it } from "vitest";
// Read as text: vite.config.ts lets tests load styles.css.
import css from "./styles.css?raw";

/** The custom properties set in the block that starts with `selector {`. */
function block(selector: string): Record<string, string> {
  const start = css.indexOf(`${selector} {`);
  if (start < 0) throw new Error(`no ${selector}`);
  const body = css.slice(start, css.indexOf("\n}", start));
  const out: Record<string, string> = {};
  for (const [, name, value] of body.matchAll(/--([a-z-]+):\s*([^;]+);/g)) {
    if (name && value) out[name] = value.trim();
  }
  return out;
}

const base = block(":root");
const themes: Record<string, Record<string, string>> = {
  mono: base,
  ivory: { ...base, ...block(':root[data-theme="ivory"]') },
  night: { ...base, ...block(':root[data-theme="night"]') },
};

/** A token's colour as RGB, following `var(--x)` within the theme. */
function rgb(theme: Record<string, string>, name: string): [number, number, number] {
  let value = theme[name];
  for (let i = 0; value?.startsWith("var(") && i < 5; i++) value = theme[value.slice(6, -1)];
  const digits = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(value ?? "")?.[1];
  if (!digits) throw new Error(`${name} is not a hex colour: ${value}`);
  const h = digits.length === 3 ? [...digits].map((c) => c + c).join("") : digits;
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as [number, number, number];
}

function luminance([r, g, b]: [number, number, number]): number {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrast(theme: Record<string, string>, a: string, b: string): number {
  const [x, y] = [luminance(rgb(theme, a)), luminance(rgb(theme, b))];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/** The colours of LaTeX code in the editor (and of paper code blocks). */
const CODE = [
  "code-command",
  "code-argument",
  "code-math-delim",
  "code-math",
  "code-number",
  "code-bracket",
  "code-error",
  "code-text",
  "editor-comment",
];

describe.each(Object.entries(themes))("code colours in theme %s", (_, theme) => {
  it.each(CODE.flatMap((fg) => ["paper", "editor-line", "editor-math"].map((bg) => [fg, bg])))(
    "%s on %s reads at 4.5:1 or more",
    (fg, bg) => {
      expect(contrast(theme, fg, bg)).toBeGreaterThanOrEqual(4.5);
    },
  );

  it.each(CODE.map((fg) => [fg]))("%s stays legible when selected (3:1 on editor-selection)", (fg) => {
    expect(contrast(theme, fg, "editor-selection")).toBeGreaterThanOrEqual(3);
  });

  it("sets paper code apart from the prose around it", () => {
    expect(contrast(theme, "code-text", "ink")).toBeGreaterThanOrEqual(1.4);
  });
});

describe.each(Object.entries(themes))("theme %s", (_, theme) => {
  it.each([
    ["ink", "paper"],
    ["ink", "chrome"],
    ["muted", "paper"],
    ["muted", "chrome"],
    ["on-accent", "accent"],
    ["disabled-ink", "paper"],
    ["placeholder", "paper"],
    ["editor-comment", "paper"],
  ])("%s on %s reads at 4.5:1 or more", (fg, bg) => {
    expect(contrast(theme, fg, bg)).toBeGreaterThanOrEqual(4.5);
  });

  it.each([
    ["line-field", "paper"],
    ["accent", "paper"],
    ["empty-mark", "paper"],
  ])("%s stands out from %s at 3:1 or more", (fg, bg) => {
    expect(contrast(theme, fg, bg)).toBeGreaterThanOrEqual(3);
  });
});

/** The body of the first rule written exactly as `selector {`. */
function rule(selector: string): string {
  const start = css.indexOf(`\n${selector} {`);
  if (start < 0) throw new Error(`no ${selector}`);
  return css.slice(start, css.indexOf("\n}", start));
}

describe("themes", () => {
  it("shows paper code in the code colour, tables in ink", () => {
    expect(rule(".code-block")).toContain("color: var(--code-text);");
    expect(rule(".code")).not.toContain("color:");
    expect(rule(".visual-block pre")).toContain("color: var(--code-text);");
  });

  it("marks the other matches of the selection with a token, not CodeMirror's green", () => {
    const match = rule(".latex-editor .cm-editor .cm-selectionMatch");
    expect(match).toContain("background: none;");
    expect(match).toContain("var(--");
  });

  it("keep PDF pages white", () => {
    for (const theme of Object.values(themes)) expect(theme.page).toBe("#fff");
  });

  it("keep black and white as it was", () => {
    expect([base.ink, base.paper, base.chrome, base.muted]).toEqual(["#111", "#fff", "#f7f7f7", "#5c5c5c"]);
    expect([base.accent, base["on-accent"]]).toEqual(["var(--ink)", "var(--paper)"]);
  });
});
