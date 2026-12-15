import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import "./i18n";
import type { SectionView } from "./api/generated";
import { Reader } from "./Reader";
import { splitPlaceholders } from "./richText";

const view: SectionView = {
  doc_id: "d",
  section_id: "s1",
  heading: "Background",
  heading_translation: { origin: "machine", status: "ok", text: "Bối cảnh" },
  level: 1,
  blocks: [
    {
      block: { type: "paragraph", id: "s1.b1", text: "We cite ⟦C1⟧ for ⟦M1⟧." },
      translation: { origin: "machine", status: "needs_review", text: "Chúng tôi trích ⟦C1⟧." },
    },
    { block: { type: "equation", id: "s1.b2", latex: "a+b" } },
    { block: { type: "paragraph", id: "s1.b3", text: "Untranslated." } },
  ],
  placeholders: {
    C1: { kind: "citation", value: "\\cite{x}" },
    M1: { kind: "math_inline", value: "x^2" },
  },
  placeholder_text: { C1: "[1]" },
};

describe("splitPlaceholders", () => {
  it("turns tokens into math, labels and text", () => {
    expect(splitPlaceholders("A ⟦M1⟧, ⟦C1⟧ ⟦Z9⟧.", view)).toEqual([
      { kind: "text", text: "A " },
      { kind: "math", latex: "x^2" },
      { kind: "text", text: ", " },
      { kind: "label", text: "[1]" },
      { kind: "text", text: " " },
      { kind: "text", text: "⟦Z9⟧" },
      { kind: "text", text: "." },
    ]);
  });
});

describe("Reader", () => {
  const cellsOf = (container: HTMLElement, id: string) =>
    Array.from(container.querySelectorAll(`[data-block="${id}"] .cell`)).map((c) =>
      c.classList.contains("translation") ? "translation" : "original",
    );

  it("puts the translation on the chosen side", () => {
    const right = render(<Reader view={view} translationSide="right" />);
    expect(cellsOf(right.container, "s1.b1")).toEqual(["original", "translation"]);
    right.unmount();
    const left = render(<Reader view={view} translationSide="left" />);
    expect(cellsOf(left.container, "s1.b1")).toEqual(["translation", "original"]);
  });

  it("outlines both sides of the clicked block, and clears on a second click", () => {
    const { container } = render(<Reader view={view} translationSide="right" />);
    const row = container.querySelector('[data-block="s1.b1"]') as HTMLElement;
    fireEvent.click(row);
    expect(row.classList.contains("on")).toBe(true);
    fireEvent.click(row);
    expect(row.classList.contains("on")).toBe(false);
  });

  it("marks translations that need review and blocks without one", () => {
    const { container, getByText } = render(<Reader view={view} translationSide="right" />);
    const b1 = container.querySelector('[data-block="s1.b1"] .translated');
    expect(b1?.classList.contains("needs-review")).toBe(true);
    expect(getByText("Chưa dịch")).toBeTruthy();
    expect(b1?.textContent).toContain("Chúng tôi trích [1].");
  });
});
