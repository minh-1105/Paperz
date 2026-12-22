import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { PaperOverview } from "../api/generated";
import { ContentsPanel } from "./ContentsPanel";

const overview: PaperOverview = {
  doc_id: "d",
  title: "T",
  authors: [],
  source: { kind: "arxiv_latex", ref: "1" },
  references: 0,
  sections: [
    { id: "s1", heading: "Intro", level: 1, translatable_blocks: 2, translated_blocks: 2, needs_review: 0 },
    { id: "s2", heading: "", level: 2, translatable_blocks: 3, translated_blocks: 1, needs_review: 0 },
  ],
};

describe("ContentsPanel", () => {
  it("lists sections, marks finished ones, and reports the one clicked", () => {
    const onSection = vi.fn();
    render(
      <ContentsPanel
        overview={{ status: "done", value: overview }}
        section="s1"
        onSection={onSection}
      />,
    );
    expect(screen.getByRole("button", { name: /Intro/ }).textContent).toContain("✓");
    fireEvent.click(screen.getByText("(Không tên)"));
    expect(onSection).toHaveBeenCalledWith("s2");
  });

  it("marks the section being translated", () => {
    render(
      <ContentsPanel
        overview={{ status: "done", value: overview }}
        section="s1"
        running="s2"
        onSection={() => {}}
      />,
    );
    const item = screen.getByRole("button", { name: /Không tên/ });
    expect(item.getAttribute("aria-busy")).toBe("true");
    expect(item.textContent).toContain("Đang dịch");
    expect(screen.getByRole("button", { name: /Intro/ }).getAttribute("aria-busy")).toBeNull();
  });

  it("shows the paper's progress in its head", () => {
    render(
      <ContentsPanel overview={{ status: "done", value: overview }} section={null} onSection={() => {}} />,
    );
    expect(screen.getByText("3/5 đoạn đã dịch")).toBeTruthy();
  });

  it("says how many blocks of a section need a look", () => {
    const section = { id: "s1", heading: "Intro", level: 1, translatable_blocks: 4, translated_blocks: 3, needs_review: 2 };
    render(
      <ContentsPanel
        overview={{ status: "done", value: { ...overview, sections: [section] } }}
        section={null}
        onSection={() => {}}
      />,
    );
    expect(screen.getByRole("button", { name: /Intro.*2 đoạn cần xem lại/ })).toBeTruthy();
  });

  it("asks for a paper when none is open", () => {
    render(<ContentsPanel section={null} onSection={() => {}} />);
    expect(screen.getByText("Chọn một paper trong Thư viện để đọc.")).toBeTruthy();
  });
});
