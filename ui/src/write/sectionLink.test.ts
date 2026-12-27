import { describe, expect, it } from "vitest";
import { outline, type OutlineItem } from "./outline";
import type { PdfOutlineItem } from "./pdfjs";
import { findBookmark, matchSections, normalTitle } from "./sectionLink";

const h = (level: OutlineItem["level"], title: string, label: string | null = null): OutlineItem => ({
  level,
  title,
  line: 1,
  label,
});
const mark = (title: string, dest: string, items: PdfOutlineItem[] = []): PdfOutlineItem => ({
  title,
  dest,
  items,
});

describe("normalTitle", () => {
  it("drops commands and braces, keeps their text, and lowers the case", () => {
    expect(normalTitle("\\emph{Attention}")).toBe("attention");
    expect(normalTitle("  A~\\textbf{Big \\textit{Nested}}\\\\ Title ")).toBe("a big nested title");
    expect(normalTitle("R\\&D  in {TeX}")).toBe("r&d in tex");
    expect(normalTitle("Giới thiệu")).toBe("giới thiệu");
  });

  it("drops math delimiters and takes the bookmark text of \\texorpdfstring", () => {
    expect(normalTitle("$O(n)$ time")).toBe("o(n) time");
    expect(normalTitle("\\texorpdfstring{$\\alpha$}{alpha} decay")).toBe("alpha decay");
    expect(normalTitle("\\texorpdfstring {$x_{i}$} {\\emph{x} i}")).toBe("x i");
    expect(normalTitle("Costs in \\$")).toBe("costs in $");
  });
});

describe("matchSections", () => {
  it("lets labels win over order", () => {
    const vi = [h(2, "Kết quả", "s:res"), h(2, "Phương pháp", "s:met")];
    const en = [h(2, "Method", "s:met"), h(2, "Results", "s:res")];
    expect(matchSections(vi, en)).toEqual([1, 0]);
  });

  // Only because its neighbours are labelled: by order alone, an extra section cannot be told
  // from the next one at its level.
  it("leaves an extra section between labelled ones unmatched, the next ones matched", () => {
    const vi = [h(2, "A", "a"), h(2, "Thêm"), h(2, "B", "b"), h(2, "C"), h(2, "D")];
    const en = [h(2, "A", "a"), h(2, "B", "b"), h(2, "C"), h(2, "D")];
    expect(matchSections(vi, en)).toEqual([0, null, 1, 2, 3]);
  });

  it("never matches different levels", () => {
    expect(matchSections([h(2, "A"), h(3, "a1")], [h(3, "A"), h(2, "a1")])).toEqual([1, null]);
    expect(matchSections([h(1, "Chương")], [h(2, "Section")])).toEqual([null]);
  });

  it("keeps a subsection inside its matched section", () => {
    const vi = [h(2, "A"), h(3, "a1"), h(2, "B"), h(3, "b1"), h(3, "b2")];
    const en = [h(2, "A"), h(3, "a1"), h(3, "a2"), h(2, "B"), h(3, "b1"), h(3, "b2")];
    expect(matchSections(vi, en)).toEqual([0, 1, 3, 4, 5]);
  });

  it("is not misled by the label of an equation under a heading", () => {
    const vi = outline("\\section{Mô hình}\n\\section{Kết quả}\n\\begin{equation}\\label{eq:1}\n");
    const en = outline("\\section{Model}\n\\begin{equation}\\label{eq:1}\n\\section{Results}\n");
    expect(matchSections(vi, en)).toEqual([0, 1]);
  });
});

describe("findBookmark", () => {
  it("takes the bookmark of the same place among headings of one title", () => {
    const items = [h(2, "A"), h(3, "Exercises"), h(2, "B"), h(3, "Exercises"), h(3, "Exercises")];
    const bookmarks = [
      mark("A", "a", [mark("Exercises", "e1")]),
      mark("B", "b", [mark("Exercises", "e2"), mark("Exercises", "e3")]),
    ];
    expect(findBookmark(bookmarks, items, 3)?.dest).toBe("e2");
    expect(findBookmark(bookmarks, items, 4)?.dest).toBe("e3");
  });

  it("matches a title with TeX markup to the bookmark's plain one", () => {
    const bookmarks = [mark("Attention", "x")];
    expect(findBookmark(bookmarks, [h(2, "\\emph{Attention}")], 0)?.dest).toBe("x");
  });

  it("is null when no bookmark has the title", () => {
    expect(findBookmark([mark("Other", "o")], [h(2, "Attention")], 0)).toBeNull();
    expect(findBookmark([], [h(2, "Attention")], 0)).toBeNull();
  });
});
