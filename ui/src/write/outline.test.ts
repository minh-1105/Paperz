import { describe, expect, it } from "vitest";
import { outline } from "./outline";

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
      { level: 1, title: "Giới thiệu", line: 2 },
      { level: 2, title: "Bối cảnh \\textbf{gần}", line: 4 },
      { level: 3, title: "A long title", line: 6 },
      { level: 1, title: "After an escaped percent", line: 7 },
    ]);
  });

  it("keeps an unclosed title to the end of its line", () => {
    expect(outline("\\section{Half\nrest}")).toEqual([{ level: 1, title: "Half", line: 1 }]);
  });
});
