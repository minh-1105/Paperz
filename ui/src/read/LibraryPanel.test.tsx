import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { PaperSummary } from "../api/generated";
import { LibraryPanel } from "./LibraryPanel";

const paper: PaperSummary = {
  doc_id: "arxiv-1706.03762v7",
  title: "Attention Is All You Need",
  authors: ["Ashish Vaswani"],
  source_kind: "arxiv_latex",
  source_ref: "1706.03762v7",
  created_at: "2026-12-14T00:00:00Z",
  updated_at: "2026-12-14T00:00:00Z",
  translatable_blocks: 14,
  translated_blocks: 12,
  needs_review: 0,
};

const base = { selected: null, onSelect: () => {}, onAdd: () => {}, adding: false };

describe("LibraryPanel", () => {
  it("lists papers and reports the one clicked", () => {
    const onSelect = vi.fn();
    render(
      <LibraryPanel {...base} papers={{ status: "done", value: [paper] }} onSelect={onSelect} />,
    );
    fireEvent.click(screen.getByText("Attention Is All You Need"));
    expect(onSelect).toHaveBeenCalledWith("arxiv-1706.03762v7");
  });

  it("says when the library is empty", () => {
    render(<LibraryPanel {...base} papers={{ status: "done", value: [] }} />);
    expect(screen.getByText("Chưa có paper nào.")).toBeTruthy();
  });

  it("opens Add paper from the plus button", () => {
    const onAdd = vi.fn();
    render(<LibraryPanel {...base} papers={{ status: "done", value: [] }} onAdd={onAdd} />);
    fireEvent.click(screen.getByRole("button", { name: "Thêm paper" }));
    expect(onAdd).toHaveBeenCalledTimes(1);
  });
});
