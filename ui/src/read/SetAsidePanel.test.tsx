import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { SetAside } from "../api/generated";
import { SetAsidePanel } from "./SetAsidePanel";

const entry: SetAside = {
  id: 7,
  block_id: "s2.b3",
  section_id: "s2",
  source_text: "Self-attention relates ⟦M1⟧ ⟦C1⟧.",
  translation: { origin: "human", status: "ok", text: "Tự chú ý liên hệ ⟦M1⟧ ⟦C1⟧." },
  placeholders: {
    M1: { kind: "math_inline", value: "x_i" },
    C1: { kind: "citation", value: "\\cite{a}" },
  },
  placeholder_text: { C1: "[1]" },
  created_at: "2026-12-15T00:00:00Z",
};

describe("SetAsidePanel", () => {
  it("lists each old translation with its math and where it was", () => {
    const { container } = render(
      <SetAsidePanel entries={{ status: "done", value: [entry] }} onReuse={() => {}} onDrop={() => {}} />,
    );
    expect(screen.getByText("Khối s2.b3 · mục s2")).toBeTruthy();
    const item = container.querySelector(".aside-item");
    expect(item?.querySelector(".v .katex")).not.toBeNull();
    expect(item?.querySelector(".v")?.textContent).toContain("[1]");
    expect(item?.textContent).toContain("Self-attention relates");
  });

  it("says when the block is gone", () => {
    render(
      <SetAsidePanel
        entries={{ status: "done", value: [{ ...entry, section_id: null }] }}
        onReuse={() => {}}
        onDrop={() => {}}
      />,
    );
    expect(screen.getByText("Khối s2.b3 (không còn)")).toBeTruthy();
  });

  it("Dùng lại and Bỏ call back with the entry", () => {
    const onReuse = vi.fn();
    const onDrop = vi.fn();
    render(
      <SetAsidePanel entries={{ status: "done", value: [entry] }} onReuse={onReuse} onDrop={onDrop} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Dùng lại" }));
    expect(onReuse).toHaveBeenCalledWith(entry);
    fireEvent.click(screen.getByRole("button", { name: "Bỏ" }));
    expect(onDrop).toHaveBeenCalledWith(entry);
  });

  it("says when nothing is set aside", () => {
    render(<SetAsidePanel entries={{ status: "done", value: [] }} onReuse={() => {}} onDrop={() => {}} />);
    expect(screen.getByText("Không còn bản dịch nào bị gác lại.")).toBeTruthy();
  });
});
