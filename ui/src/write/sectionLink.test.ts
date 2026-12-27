import { describe, expect, it } from "vitest";
import { outline, type OutlineItem } from "./outline";
import type { PdfOutlineItem } from "./pdfjs";
import { earlierKeys, findBookmark, firstBookmark, matchSections, normalTitle } from "./sectionLink";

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

describe("normalTitle against hyperref's bookmark text", () => {
  it("takes TeX dashes for the dashes they make", () => {
    expect(normalTitle("Cauchy--Schwarz")).toBe(normalTitle("Cauchy–Schwarz"));
    expect(normalTitle("rotate---stretch")).toBe(normalTitle("rotate—stretch"));
    expect(normalTitle("Pre-training")).toBe("pre-training");
  });

  it("keeps the letters after math, without its commands, sub- and superscripts", () => {
    const want = "hyperparameter transfer: p";
    expect(normalTitle("Hyperparameter transfer: $\\mu$P")).toBe(want);
    expect(normalTitle("Hyperparameter transfer: P")).toBe(want);
    expect(normalTitle("Hyperparameter transfer: μP")).toBe(want);
    expect(normalTitle("$n$-grams")).toBe("n-grams");
    expect(normalTitle("The space $\\mathbb{R}^n$")).toBe(normalTitle("The space Rn"));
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

describe("headings of a real book", () => {
  // As in the maintainer's book: a numbered part, TeX dashes, math in a title, starred
  // headings and paragraphs, which have no bookmark.
  const tex = [
    "\\part{Machine Learning from Scratch}",
    "\\section{Vectors}",
    "\\subsection{Cauchy--Schwarz and the triangle inequality}",
    "\\subsection*{Exercises}",
    "\\subsection{Hyperparameter transfer: $\\mu$P}",
    "\\section{Every matrix is rotate--stretch--rotate}",
    "\\paragraph{Construction.}",
    "\\part{Deep Learning}",
  ].join("\n");
  const bookmarks = [
    mark("I Machine Learning from Scratch", "p1", [
      mark("Vectors", "s1", [
        mark("Cauchy–Schwarz and the triangle inequality", "cs"),
        mark("Hyperparameter transfer: P", "mu"),
      ]),
      mark("Every matrix is rotate–stretch–rotate", "svd"),
    ]),
    mark("II Deep Learning", "p2"),
  ];
  const items = outline(tex);

  it("finds the bookmark of every numbered heading", () => {
    const found = items.map((_, i) => findBookmark(bookmarks, items, i)?.dest ?? null);
    expect(found).toEqual(["p1", "s1", "cs", null, "mu", "svd", null, "p2"]);
  });

  it("goes to the nearest earlier heading with a bookmark for one without", () => {
    expect(firstBookmark(bookmarks, earlierKeys(items, 3))?.dest).toBe("cs");
    expect(firstBookmark(bookmarks, earlierKeys(items, 6))?.dest).toBe("svd");
    expect(firstBookmark([], earlierKeys(items, 6))).toBeNull();
    expect(earlierKeys(items, 0)).toEqual([]);
  });

  it("takes a part's number in its bookmark only when no bookmark has the title itself", () => {
    const plain = [mark("Deep Learning", "plain"), mark("II Deep Learning", "numbered")];
    expect(findBookmark(plain, [h(0, "Deep Learning")], 0)?.dest).toBe("plain");
    expect(findBookmark([mark("Mild assumptions", "m")], [h(2, "Assumptions")], 0)).toBeNull();
    expect(findBookmark([mark("2.1 Assumptions", "n")], [h(2, "Assumptions")], 0)?.dest).toBe("n");
  });
});
