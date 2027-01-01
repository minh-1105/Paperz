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

/** A colour in CIELAB (D65). */
function lab(theme: Record<string, string>, name: string): [number, number, number] {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  const [r, g, b] = rgb(theme, name).map(lin) as [number, number, number];
  const x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
  const y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  const z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
  const f = (t: number) => (t > 0.008856 ? Math.cbrt(t) : 7.787 * t + 16 / 116);
  return [116 * f(y) - 16, 500 * (f(x) - f(y)), 200 * (f(y) - f(z))];
}

/** How far apart two colours look (CIEDE2000): under about 10, small text in the two is hard
 *  to tell apart. */
function distance(theme: Record<string, string>, p: string, q: string): number {
  const [l1, a1, b1] = lab(theme, p);
  const [l2, a2, b2] = lab(theme, q);
  const rad = Math.PI / 180;
  const cBar = (Math.hypot(a1, b1) + Math.hypot(a2, b2)) / 2;
  const g = 0.5 * (1 - Math.sqrt(cBar ** 7 / (cBar ** 7 + 25 ** 7)));
  const [a1p, a2p] = [(1 + g) * a1, (1 + g) * a2];
  const [c1, c2] = [Math.hypot(a1p, b1), Math.hypot(a2p, b2)];
  const hue = (b: number, a: number) => ((Math.atan2(b, a) / rad) % 360 + 360) % 360;
  const [h1, h2] = [hue(b1, a1p), hue(b2, a2p)];
  let dh = h2 - h1;
  if (c1 * c2 === 0) dh = 0;
  else if (dh > 180) dh -= 360;
  else if (dh < -180) dh += 360;
  const dH = 2 * Math.sqrt(c1 * c2) * Math.sin((dh / 2) * rad);
  const lMean = (l1 + l2) / 2;
  const cMean = (c1 + c2) / 2;
  let hMean = h1 + h2;
  if (c1 * c2 !== 0) hMean = Math.abs(h1 - h2) <= 180 ? (h1 + h2) / 2 : (h1 + h2 + (h1 + h2 < 360 ? 360 : -360)) / 2;
  const t =
    1 -
    0.17 * Math.cos((hMean - 30) * rad) +
    0.24 * Math.cos(2 * hMean * rad) +
    0.32 * Math.cos((3 * hMean + 6) * rad) -
    0.2 * Math.cos((4 * hMean - 63) * rad);
  const rc = 2 * Math.sqrt(cMean ** 7 / (cMean ** 7 + 25 ** 7));
  const rt = -Math.sin(2 * 30 * Math.exp(-(((hMean - 275) / 25) ** 2)) * rad) * rc;
  const sl = 1 + (0.015 * (lMean - 50) ** 2) / Math.sqrt(20 + (lMean - 50) ** 2);
  const sc = 1 + 0.045 * cMean;
  const sh = 1 + 0.015 * cMean * t;
  const [dl, dc] = [(l2 - l1) / sl, (c2 - c1) / sc];
  return Math.sqrt(dl ** 2 + dc ** 2 + (dH / sh) ** 2 + rt * dc * (dH / sh));
}

describe("distance", () => {
  it("gives the known values", () => {
    const theme = { grey: "#808080", white: "#ffffff", black: "#000000", red: "#a31515", brick: "#b3261e" };
    expect(distance(theme, "grey", "grey")).toBe(0);
    expect(distance(theme, "white", "black")).toBeCloseTo(100, 0);
    // The two reds Black and white first had for arguments and errors: too close to tell apart.
    expect(distance(theme, "red", "brick")).toBeCloseTo(4.2, 1);
  });
});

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

  const EDITOR = CODE.filter((name) => name !== "code-text");
  it.each([...EDITOR.flatMap((p, i) => EDITOR.slice(i + 1).map((q) => [p, q])), ...EDITOR.map((p) => [p, "ink"])])(
    "%s and %s look apart (CIEDE2000 15 or more)",
    (p, q) => {
      expect(distance(theme, p, q)).toBeGreaterThanOrEqual(15);
    },
  );

  it("shows paper code on a reader row that is hovered or picked (4.5:1)", () => {
    expect(contrast(theme, "code-text", "row-hover")).toBeGreaterThanOrEqual(4.5);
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
    ["on-accent", "accent-hover"],
    ["disabled-ink", "paper"],
    ["placeholder", "paper"],
    ["editor-comment", "paper"],
  ])("%s on %s reads at 4.5:1 or more", (fg, bg) => {
    expect(contrast(theme, fg, bg)).toBeGreaterThanOrEqual(4.5);
  });

  it.each([
    ["line-field", "paper"],
    ["accent", "paper"],
    ["accent", "chrome"],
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
    const hover = css.indexOf("\n.pdf-toolbar .ibtn:hover");
    expect(hover).toBeGreaterThan(0);
    expect(css.indexOf('\n.pdf-zoom .zbtn[aria-pressed="true"] {')).toBeGreaterThan(hover);
  });

  it("dims a disabled button to half", () => {
    expect(rule(".pdf-toolbar .ibtn:disabled")).toContain("opacity: 0.5;");
  });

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
});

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
