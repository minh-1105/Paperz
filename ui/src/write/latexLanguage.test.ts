import { describe, expect, it } from "vitest";
import { EditorState } from "@codemirror/state";
import { ensureSyntaxTree, foldable } from "@codemirror/language";
import { highlightTree } from "@lezer/highlight";
import { latexHighlight, latexSupport, mathRanges } from "./latexLanguage";

const spans = (text: string) => mathRanges(text).map(([a, b]) => text.slice(a, b));

describe("mathRanges", () => {
  it("finds inline and display math", () => {
    const text = "A $x^2$ and \\(y\\), $$z$$ and \\[w\\].\n\\begin{align*}a&=b\\end{align*}";
    expect(spans(text)).toEqual(["$x^2$", "\\(y\\)", "$$z$$", "\\[w\\]", "\\begin{align*}a&=b\\end{align*}"]);
  });

  it("skips comments and escaped dollars", () => {
    expect(spans("costs \\$5 and \\$6")).toEqual([]);
    expect(spans("% $not math$\n$yes$")).toEqual(["$yes$"]);
    expect(spans("50\\% then $m$")).toEqual(["$m$"]);
  });

  it("does not pair an escaped dollar with a later one", () => {
    expect(spans("costs \\$5 and $x$ and $y$")).toEqual(["$x$", "$y$"]);
  });

  it("reads a line break before [ or ( as text, not as math", () => {
    expect(spans("a & b \\\\[2pt] c & d \\\\(e) $f$ \\]")).toEqual(["$f$"]);
    expect(spans("end\\\\$x$")).toEqual(["$x$"]);
  });
});

describe("environment folding", () => {
  const state = (doc: string) => EditorState.create({ doc, extensions: latexSupport() });

  it("folds a begin line down to the line before its end", () => {
    const s = state("\\begin{itemize}\n\\item a\n\\begin{itemize}\n\\item b\n\\end{itemize}\n\\end{itemize}");
    const first = s.doc.line(1);
    expect(foldable(s, first.from, first.to)).toEqual({ from: first.to, to: s.doc.line(5).to });
  });

  it("does not fold an environment on one or two lines", () => {
    const one = state("\\begin{x}a\\end{x}");
    expect(foldable(one, 0, one.doc.line(1).to)).toBeNull();
    const two = state("\\begin{x}\n\\end{x}");
    expect(foldable(two, 0, two.doc.line(1).to)).toBeNull();
  });
});

describe("latexHighlight", () => {
  /** The highlight class of each token of `doc`, by its text. */
  function classes(doc: string): Map<string, string> {
    const state = EditorState.create({ doc, extensions: latexSupport() });
    const tree = ensureSyntaxTree(state, doc.length, 5000);
    if (!tree) throw new Error("no tree");
    const out = new Map<string, string>();
    highlightTree(tree, latexHighlight, (from, to, cls) => out.set(doc.slice(from, to), cls));
    return out;
  }

  it("colours each kind of token by its own class", () => {
    const c = classes("\\begin{itemize} $\\frac{x}{2}$ % c");
    expect(c.get("\\begin")).toBeDefined();
    expect(c.get("\\frac")).toBe(c.get("\\begin"));
    const kinds = [c.get("\\begin"), c.get("itemize"), c.get("$"), c.get("x"), c.get("2"), c.get("{"), c.get("% c")];
    for (const kind of kinds) expect(kind).toBeDefined();
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  /** The class stex gives an unmatched closing brace: its error. */
  const errorClass = () => classes("a }").get("}");

  it("does not mark valid math as an error", () => {
    expect(errorClass()).toBeDefined();
    const c = classes("\\[ f(x) = y. \\] $\\text{với mọi} \\|v\\| \\, a \\\\ b \\ c$");
    expect([...c.values()]).not.toContain(errorClass());
  });

  it("colours a math environment like inline math", () => {
    const inline = classes("$x^2$");
    const env = classes("\\begin{equation}\nx^2 + \\alpha\n\\end{equation}");
    expect(env.get("x")).toBe(inline.get("x"));
    expect(env.get("2")).toBe(inline.get("2"));
    expect(env.get("\\alpha")).toBe(inline.get("\\begin") ?? env.get("\\begin"));
    expect(env.get("equation")).toBe(classes("\\begin{itemize}").get("itemize"));
  });

  it("colours an environment name inside math as an argument", () => {
    const c = classes("\\[ \\begin{aligned} a \\end{aligned} \\]");
    expect(c.get("aligned")).toBe(classes("\\begin{itemize}").get("itemize"));
    expect(c.get("a")).toBe(classes("$a$").get("a"));
  });

  it("reads every colour from a token", () => {
    const rules = latexHighlight.module?.getRules() ?? "";
    for (const token of ["command", "argument", "math-delim", "math", "number", "bracket", "error"]) {
      expect(rules).toContain(`var(--code-${token})`);
    }
    expect(rules).toContain("var(--editor-comment)");
    expect(rules).not.toMatch(/#[0-9a-f]{3,6}\b/i);
    expect(rules).not.toContain("font-weight");
  });
});
