import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { StoredTerm } from "../api/generated";
import { GlossaryPanel, sortTerms } from "./GlossaryPanel";
import type { Glossary } from "./useGlossary";

const term = (id: number, source: string, status: StoredTerm["status"], by = "user"): StoredTerm => ({
  id,
  source_term: source,
  target_term: `${source} (vi)`,
  keep_english: false,
  status,
  note: null,
  proposed_by: by,
  created_at: "2026-12-16T00:00:00Z",
  updated_at: "2026-12-16T00:00:00Z",
});

const terms = [
  term(1, "softmax", "approved"),
  term(2, "dropout", "pending", "agent:terminology"),
  term(3, "beam search", "rejected"),
  term(4, "BLEU", "pending", "mcp:Claude Desktop"),
];

function glossary(over: Partial<Glossary> = {}): Glossary {
  return {
    terms: { status: "done", value: terms },
    pending: 2,
    errors: {},
    addError: null,
    approve: vi.fn(),
    reject: vi.fn(),
    remove: vi.fn(),
    add: vi.fn(() => Promise.resolve(true)),
    propose: vi.fn(),
    proposal: null,
    ...over,
  };
}

const at = { docId: "d1", sectionId: "s1" };
const item = (id: number) => document.querySelector(`[data-term="${id}"]`) as HTMLElement;

describe("sortTerms", () => {
  it("puts pending first, then approved, then rejected, by source", () => {
    expect(sortTerms(terms).map((t) => t.id)).toEqual([4, 2, 1, 3]);
  });
});

describe("GlossaryPanel", () => {
  it("offers Duyệt and Bỏ on pending terms, Xoá on decided ones", () => {
    const g = glossary();
    render(<GlossaryPanel glossary={g} at={at} onOpenSettings={() => {}} />);
    fireEvent.click(within(item(2)).getByRole("button", { name: "Duyệt" }));
    expect(g.approve).toHaveBeenCalledWith(2);
    fireEvent.click(within(item(4)).getByRole("button", { name: "Bỏ" }));
    expect(g.reject).toHaveBeenCalledWith(4);
    expect(within(item(1)).queryByRole("button", { name: "Duyệt" })).toBeNull();
    expect(within(item(1)).getByText("Đã duyệt")).toBeTruthy();
    fireEvent.click(within(item(3)).getByRole("button", { name: "Xoá" }));
    expect(g.remove).toHaveBeenCalledWith(3);
  });

  it("says who proposed a term", () => {
    render(<GlossaryPanel glossary={glossary()} at={at} onOpenSettings={() => {}} />);
    expect(within(item(2)).getByText("đề xuất bởi tác tử Thuật ngữ")).toBeTruthy();
    expect(within(item(4)).getByText("đề xuất bởi Claude Desktop")).toBeTruthy();
  });

  it("adds a term kept in English once the source is filled", () => {
    const g = glossary();
    render(<GlossaryPanel glossary={g} at={at} onOpenSettings={() => {}} />);
    const add = screen.getByRole("button", { name: "Thêm" }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Tiếng Anh"), { target: { value: " transformer " } });
    expect(add.disabled).toBe(true);
    fireEvent.click(screen.getByLabelText("Giữ tiếng Anh"));
    expect(add.disabled).toBe(false);
    fireEvent.click(add);
    expect(g.add).toHaveBeenCalledWith({
      source_term: "transformer",
      target_term: null,
      keep_english: true,
      note: null,
    });
  });

  it("shows a refused approve on its term", () => {
    render(
      <GlossaryPanel
        glossary={glossary({ errors: { 2: "already_approved" } })}
        at={at}
        onOpenSettings={() => {}}
      />,
    );
    expect(within(item(2)).getByText("Đã có bản duyệt cho thuật ngữ này.")).toBeTruthy();
  });

  it("proposes for the section on screen only", () => {
    const g = glossary();
    const { rerender } = render(<GlossaryPanel glossary={g} at={at} onOpenSettings={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Đề xuất thuật ngữ cho mục này" }));
    expect(g.propose).toHaveBeenCalledWith("d1", "s1");
    rerender(<GlossaryPanel glossary={g} at={null} onOpenSettings={() => {}} />);
    expect(screen.queryByRole("button", { name: "Đề xuất thuật ngữ cho mục này" })).toBeNull();
  });

  it("shows progress, then the result, for the section it ran on", () => {
    const running = glossary({ proposal: { ...at, running: { done: 1, total: 2 } } });
    const { rerender } = render(
      <GlossaryPanel glossary={running} at={at} onOpenSettings={() => {}} />,
    );
    const button = screen.getByRole("button", { name: "Đang đọc 1/2" }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    rerender(
      <GlossaryPanel glossary={glossary({ proposal: { ...at, proposed: 2 } })} at={at} onOpenSettings={() => {}} />,
    );
    expect(screen.getByText("Đã đề xuất 2 thuật ngữ.")).toBeTruthy();
    rerender(
      <GlossaryPanel
        glossary={glossary({ proposal: { ...at, proposed: 2 } })}
        at={{ docId: "d1", sectionId: "s2" }}
        onOpenSettings={() => {}}
      />,
    );
    expect(screen.queryByText("Đã đề xuất 2 thuật ngữ.")).toBeNull();
  });

  it("a missing key says so and opens Settings", () => {
    const onOpenSettings = vi.fn();
    render(
      <GlossaryPanel
        glossary={glossary({ proposal: { ...at, error: "missing_key:openai" } })}
        at={at}
        onOpenSettings={onOpenSettings}
      />,
    );
    expect(screen.getByText("Chưa có API key cho openai. Lưu key trong Cài đặt.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Mở Cài đặt" }));
    expect(onOpenSettings).toHaveBeenCalled();
  });
});
