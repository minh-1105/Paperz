import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "./i18n";
import type { PaperSummary } from "./api/generated";
import { Sidebar } from "./Sidebar";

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

describe("Sidebar", () => {
  it("lists papers and reports the one clicked", () => {
    const onSelect = vi.fn();
    render(
      <Sidebar papers={{ status: "done", value: [paper] }} selected={null} onSelect={onSelect} />,
    );
    fireEvent.click(screen.getByText("Attention Is All You Need"));
    expect(onSelect).toHaveBeenCalledWith("arxiv-1706.03762v7");
  });

  it("says when the library is empty", () => {
    render(<Sidebar papers={{ status: "done", value: [] }} selected={null} onSelect={() => {}} />);
    expect(screen.getByText("Chưa có paper nào.")).toBeTruthy();
  });
});
