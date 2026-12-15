import { describe, expect, it } from "vitest";
import { EditorState } from "@codemirror/state";
import { foldable } from "@codemirror/language";
import { latexSupport, mathRanges } from "./latexLanguage";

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
