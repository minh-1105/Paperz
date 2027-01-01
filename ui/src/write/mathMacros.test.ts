import { describe, expect, it } from "vitest";
import { mathMacros } from "./mathMacros";

describe("mathMacros", () => {
  it("reads \\newcommand, \\renewcommand and \\providecommand with their bodies", () => {
    const text = [
      "\\newcommand{\\R}{\\mathbb{R}}",
      "\\newcommand{\\vtheta}{\\bm{\\theta}}",
      "\\renewcommand\\vx{\\bm{x}}",
      "\\providecommand*{\\norm}[1]{\\left\\|#1\\right\\|}",
      "\\newcommand {\\set} [2] { \\{#1 \\mid #2\\} }",
    ].join("\n");
    expect(mathMacros(text)).toEqual({
      "\\R": "\\mathbb{R}",
      "\\vtheta": "\\bm{\\theta}",
      "\\vx": "\\bm{x}",
      "\\norm": "\\left\\|#1\\right\\|",
      "\\set": " \\{#1 \\mid #2\\} ",
    });
  });

  it("turns \\DeclareMathOperator into \\operatorname, starred with limits", () => {
    const text = "\\DeclareMathOperator{\\tr}{tr}\n\\DeclareMathOperator*{\\argmin}{arg\\,min}";
    expect(mathMacros(text)).toEqual({
      "\\tr": "\\operatorname{tr}",
      "\\argmin": "\\operatorname*{arg\\,min}",
    });
  });

  it("reads \\def with its parameters", () => {
    expect(mathMacros("\\def\\pair#1#2{(#1,#2)}\n\\def\\eps{\\varepsilon}")).toEqual({
      "\\pair": "(#1,#2)",
      "\\eps": "\\varepsilon",
    });
  });

  it("skips definitions in comments, with an optional argument, or left open", () => {
    const text = [
      "% \\newcommand{\\gone}{x}",
      "\\newcommand{\\opt}[2][a]{#1+#2}",
      "\\newcommand{\\open}{\\frac{1}",
      "\\newcommand{\\ok}{y}",
    ].join("\n");
    expect(mathMacros(text)).toEqual({ "\\ok": "y" });
  });

  it("keeps the last of two definitions of one name", () => {
    expect(mathMacros("\\newcommand{\\v}{a}\n\\renewcommand{\\v}{b}")).toEqual({ "\\v": "b" });
  });
});
