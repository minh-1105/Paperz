import { describe, expect, it } from "vitest";
import { childrenEnd, currentHeading, outline } from "./outline";

describe("outline", () => {
  it("lists headings with their level and line", () => {
    const text = [
      "\\documentclass{article}",
      "\\section{Giới thiệu}",
      "Text.",
      "\\subsection*{Bối cảnh \\textbf{gần}}",
      "% \\section{Commented out}",
      "\\subsubsection[short]{A long title}",
      "50\\% done \\section{After an escaped percent}",
    ].join("\n");
    expect(outline(text)).toEqual([
      { level: 2, title: "Giới thiệu", line: 2, label: null },
      { level: 3, title: "Bối cảnh \\textbf{gần}", line: 4, label: null },
      { level: 4, title: "A long title", line: 6, label: null },
      { level: 2, title: "After an escaped percent", line: 7, label: null },
    ]);
  });

  it("takes the next line's label only when the line starts with it", () => {
    const text = "\\section{A}\n\\begin{equation}\\label{eq:1}\n\\section{B}\n  \\label{s:b}\n\\section{C}\\label{s:c}";
    expect(outline(text).map((i) => i.label)).toEqual([null, "s:b", "s:c"]);
  });

  it("leaves a \\label inside the title out of it, and takes it as the label", () => {
    expect(outline("\\section{A\\label{x}}\n\\subsection{B \\label{y} C}")).toEqual([
      { level: 2, title: "A", line: 1, label: "x" },
      { level: 3, title: "B C", line: 2, label: "y" },
    ]);
  });

  it("keeps an unclosed title to the end of its line", () => {
    expect(outline("\\section{Half\nrest}")).toEqual([{ level: 2, title: "Half", line: 1, label: null }]);
  });

  it("reads every level from part to paragraph", () => {
    const text = [
      "\\part{Basics}",
      "\\chapter*{Start}",
      "\\section{S}",
      "\\subsection{SS}",
      "\\subsubsection{SSS}",
      "\\paragraph{Note}",
      "$\\partial{f}$",
    ].join("\n");
    expect(outline(text).map((item) => [item.level, item.title])).toEqual([
      [0, "Basics"],
      [1, "Start"],
      [2, "S"],
      [3, "SS"],
      [4, "SSS"],
      [5, "Note"],
    ]);
  });
});

describe("outline labels", () => {
  const labels = (text: string) => outline(text).map((item) => item.label);

  it("takes a label on the heading's line, after the heading", () => {
    expect(labels("\\section{A}\\label{sec:a}")).toEqual(["sec:a"]);
    expect(labels("\\label{before}\\section{A}")).toEqual([null]);
    expect(labels("\\section{A}\\label{sec:a}\\label{sec:other}")).toEqual(["sec:a"]);
  });

  it("takes a label on the next line that is not empty or a comment", () => {
    expect(labels("\\section{A}\n\\label{sec:a}")).toEqual(["sec:a"]);
    expect(labels("\\section{A}\n\n  % note\n\\label{sec:a}")).toEqual(["sec:a"]);
  });

  it("leaves out labels further down or in comments", () => {
    expect(labels("\\section{A}\nText.\n\\label{eq:1}")).toEqual([null]);
    expect(labels("\\section{A} % \\label{sec:a}")).toEqual([null]);
  });

  it("does not take the label of the heading that follows", () => {
    expect(labels("\\section{A}\n\\subsection{B}\\label{b}")).toEqual([null, "b"]);
    expect(labels("\\section{A} \\subsection{B}\\label{b}")).toEqual([null, "b"]);
  });
});

const BOOK = outline(
  [
    "\\part{One}", // 1
    "\\section{A}",
    "Text.",
    "\\section{B}", // 4
    "Text.",
    "\\subsection{B1}",
    "\\part{Two}", // 7
  ].join("\n"),
);

describe("currentHeading", () => {
  it("is the last heading at or before the line", () => {
    expect(currentHeading(BOOK, 4)).toBe(2);
    expect(currentHeading(BOOK, 5)).toBe(2);
    expect(currentHeading(BOOK, 99)).toBe(4);
  });

  it("is null before the first heading", () => {
    expect(currentHeading(outline("Text.\n\\section{A}"), 1)).toBeNull();
    expect(currentHeading([], 1)).toBeNull();
  });
});

describe("childrenEnd", () => {
  it("is the index after the last descendant", () => {
    expect(childrenEnd(BOOK, 0)).toBe(4);
    expect(childrenEnd(BOOK, 1)).toBe(2);
    expect(childrenEnd(BOOK, 2)).toBe(4);
    expect(childrenEnd(BOOK, 4)).toBe(5);
  });
});
