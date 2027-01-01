import { afterEach, describe, expect, it } from "vitest";
import { EditorState } from "@codemirror/state";
import { EditorView, showTooltip } from "@codemirror/view";
import { mathAtCursor, mathPreview } from "./mathPreview";
import { NO_SOURCES, type ProjectSources } from "./projectSources";

describe("mathAtCursor", () => {
  it("finds inline math around the cursor", () => {
    expect(mathAtCursor("a $x^2$ b", 4)).toEqual({ from: 2, to: 7, latex: "x^2", display: false });
    expect(mathAtCursor("a $x^2$ b", 1)).toBeNull();
    expect(mathAtCursor("a $x^2$ b", 8)).toBeNull();
  });

  it("draws display math and environments KaTeX knows another way", () => {
    expect(mathAtCursor("\\[a+b\\]", 3)).toMatchObject({ latex: "a+b", display: true });
    const align = "\\begin{align}a&=b\\label{e}\\\\c\\nonumber\\end{align}";
    expect(mathAtCursor(align, 15)).toMatchObject({ latex: "\\begin{aligned}a&=b\\\\c\\end{aligned}", display: true });
    expect(mathAtCursor("\\begin{equation*}x\\end{equation*}", 18)?.latex).toBe("x");
  });

  it("finds nothing in unclosed math", () => {
    expect(mathAtCursor("\\[\\frac{a", 5)).toBeNull();
  });
});

describe("mathPreview", () => {
  let view: EditorView | null = null;
  let offs = 0;
  afterEach(() => {
    view?.destroy();
    view = null;
    offs = 0;
  });

  const mount = (doc: string, at: number, project: ProjectSources = NO_SOURCES) => {
    view = new EditorView({
      parent: document.body,
      state: EditorState.create({
        doc,
        selection: { anchor: at },
        extensions: mathPreview({ off: "Off", label: "Preview", onOff: () => offs++, project: () => project }),
      }),
    });
    return view;
  };
  const box = () => document.querySelector(".cm-math-preview");

  it("shows the math at the cursor and follows it out", () => {
    const v = mount("a $x$ b", 3);
    expect(box()?.querySelector(".katex")).not.toBeNull();
    v.dispatch({ selection: { anchor: 0 } });
    expect(box()).toBeNull();
  });

  it("shows KaTeX's message as text for a bad formula", () => {
    mount("$\\frac{a}$", 2);
    expect(box()?.querySelector(".cm-math-preview-error")?.textContent).toMatch(/KaTeX/);
  });

  it("draws commands the file defines", () => {
    const doc = "\\newcommand{\\vx}{\\bm{x}}\n\\newcommand{\\R}{\\mathbb{R}}\n\\DeclareMathOperator*{\\argmin}{arg\\,min}\n\n$\\vx\\in\\R^n, \\argmin_x f$";
    mount(doc, doc.length - 3);
    expect(box()?.querySelector(".cm-math-preview-error")).toBeNull();
    expect(box()?.querySelector(".katex")).not.toBeNull();
  });

  it("draws commands other project files define", () => {
    const project: ProjectSources = {
      texts: [{ path: "macros.tex", text: "\\newcommand{\\E}{\\mathbb{E}}\n\\newcommand{\\v}{\\frac{1}" }],
      images: [],
      texFiles: [],
    };
    mount("$\\E[x]$", 2, project);
    expect(box()?.querySelector(".cm-math-preview-error")).toBeNull();
  });

  it("stands in for \\ensuremath, \\xspace and \\textsc, which KaTeX lacks", () => {
    const doc = "\\newcommand{\\R}{\\ensuremath{\\mathbb{R}}\\xspace}\n\n$\\R + \\textsc{hash}(x)$";
    mount(doc, doc.length - 3);
    expect(box()?.querySelector(".cm-math-preview-error")).toBeNull();
  });

  it("hides on Escape until the cursor leaves the math", () => {
    const v = mount("$xy$ and $z$", 2);
    v.contentDOM.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(box()).toBeNull();
    v.dispatch({ selection: { anchor: 3 } });
    expect(box()).toBeNull();
    v.dispatch({ selection: { anchor: 10 } });
    expect(box()).not.toBeNull();
  });

  it("sits above the cursor's line in math over several lines", () => {
    const doc = "\\begin{align}\na &= b \\\\\nc &= d\n\\end{align}";
    const v = mount(doc, doc.indexOf("c &"));
    const at = () => v.state.facet(showTooltip).find((t) => t !== null)?.pos;
    expect(at()).toBe(doc.indexOf("c &"));
    v.dispatch({ selection: { anchor: doc.indexOf("b ") } });
    expect(at()).toBe(doc.indexOf("a &"));
    v.destroy();
    const inline = mount("text $x + y$", 8);
    expect(inline.state.facet(showTooltip).find((t) => t !== null)?.pos).toBe(5);
  });

  it("turns off from its button", () => {
    mount("$x$", 1);
    (box()?.querySelector("button") as HTMLButtonElement).click();
    expect(offs).toBe(1);
  });
});
