import { describe, expect, it } from "vitest";
// Read as text: vite.config.ts lets tests load styles.css.
import css from "../styles.css?raw";
import main from "../main.tsx?raw";

/** The declarations of the first rule whose selector is exactly `selector`. */
function rule(selector: string): string {
  const at = css.indexOf(`\n${selector} {`);
  if (at === -1) return "";
  return css.slice(at, css.indexOf("}", at));
}

describe("bundled weights", () => {
  it("bundles Be Vietnam Pro 500, the weight affectUI items ask for", () => {
    expect(main).toContain('"@fontsource/be-vietnam-pro/500.css"');
  });
});

describe("quick open and editor styles", () => {
  it("marks the selected quick open row by shape, not only by colour", () => {
    expect(rule(".quick-row.on")).toMatch(/outline:|box-shadow:|border/);
  });

  it("keeps LaTeX source in plain glyphs, without the mono font's ligatures", () => {
    expect(rule(".latex-editor .cm-scroller")).toContain("font-variant-ligatures: none");
  });
});

describe("menus over the side panel", () => {
  const z = (selector: string) => Number(/z-index:\s*(\d+)/.exec(rule(selector))?.[1] ?? NaN);

  it("draws the top bar's menus above the panel lying over the panes", () => {
    expect(z(".menu")).toBeGreaterThan(z(".side.overlay"));
  });
});

describe("the PDF toolbar above the editor", () => {
  it("keeps the editor's own layers (its search panel) under the toolbar's menus", () => {
    expect(rule(".editor-pane")).toContain("isolation: isolate");
    expect(rule(".pane-toolbar")).toMatch(/position: relative/);
    expect(rule(".pane-toolbar")).toMatch(/z-index: [1-9]/);
  });

  it("runs the toolbar across the whole frame, over both panes and the divider", () => {
    expect(rule(".write-panes.hosted")).toContain("grid-template-rows: auto minmax(0, 1fr);");
    expect(rule(".write-panes > .pane-toolbar")).toContain("grid-column: 1 / -1;");
  });
});
