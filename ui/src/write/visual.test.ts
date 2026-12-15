import { describe, expect, it } from "vitest";
import { inline, stripComment, visualBlocks } from "./visual";

describe("visual", () => {
  it("drops comments but keeps escaped percent signs", () => {
    expect(stripComment("50\\% done % note")).toBe("50\\% done ");
  });

  it("reads inline styling, math, escapes and other commands", () => {
    expect(inline("A \\textbf{bold} and $x^2$ at 5\\% --- see \\cite{k}~x")).toEqual([
      { kind: "text", text: "A " },
      { kind: "text", text: "bold", style: "bold" },
      { kind: "text", text: " and " },
      { kind: "math", latex: "x^2" },
      { kind: "text", text: " at 5% — see " },
      { kind: "command", text: "\\cite{k}" },
      { kind: "text", text: "\u00a0x" },
    ]);
  });

  it("reads the body: title, headings, paragraphs, math, code and commands, with lines", () => {
    const tex = [
      "\\documentclass{article}", // 1
      "\\title{My \\emph{Paper}}", // 2
      "\\begin{document}", // 3
      "\\maketitle", // 4
      "\\section{Intro} % first", // 5
      "Some text", // 6
      "goes on.", // 7
      "", // 8
      "\\begin{align*}", // 9
      "a &= b \\\\", // 10
      "c &= d", // 11
      "\\end{align*}", // 12
      "\\begin{verbatim}", // 13
      "x = 1 % kept", // 14
      "\\end{verbatim}", // 15
      "\\[ e = mc^2 \\]", // 16
      "\\subsection*{More}", // 17
      "\\textbf{Bold} start.", // 18
      "\\end{document}", // 19
      "after", // 20
    ].join("\n");
    expect(visualBlocks(tex)).toEqual([
      { kind: "title", text: [{ kind: "text", text: "My " }, { kind: "text", text: "Paper", style: "italic" }], line: 2 },
      { kind: "command", text: "\\maketitle", line: 4 },
      { kind: "heading", level: 1, text: [{ kind: "text", text: "Intro" }], line: 5 },
      { kind: "paragraph", text: [{ kind: "text", text: "Some text goes on." }], line: 6 },
      { kind: "math", latex: "\\begin{aligned}\na &= b \\\\\nc &= d\n\\end{aligned}", line: 9 },
      { kind: "code", text: "x = 1 % kept", line: 13 },
      { kind: "math", latex: "e = mc^2", line: 16 },
      { kind: "heading", level: 2, text: [{ kind: "text", text: "More" }], line: 17 },
      { kind: "paragraph", text: [{ kind: "text", text: "Bold", style: "bold" }, { kind: "text", text: " start." }], line: 18 },
    ]);
  });

  it("reads a file without \\begin{document} as a whole", () => {
    expect(visualBlocks("\\section{A}\ntext")).toEqual([
      { kind: "heading", level: 1, text: [{ kind: "text", text: "A" }], line: 1 },
      { kind: "paragraph", text: [{ kind: "text", text: "text" }], line: 2 },
    ]);
  });
});
