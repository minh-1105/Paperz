import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import type { SearchHit, SearchResults } from "../api/generated";
import { SEARCH_DELAY_MS, SearchPanel, cleanSnippet } from "./SearchPanel";

describe("cleanSnippet formatting", () => {
  it("drops formatting marks instead of showing ⋯", () => {
    expect(cleanSnippet("a ⟦F1⟧bold⟦/F1⟧ ⟦M1⟧ b")).toBe("a bold ⋯ b");
  });
});

describe("cleanSnippet", () => {
  it("turns whole tokens into ⋯ and drops cut ones", () => {
    expect(cleanSnippet("a ⟦M1⟧ b")).toBe("a ⋯ b");
    expect(cleanSnippet("M1⟧ rest")).toBe(" rest");
    expect(cleanSnippet("text ⟦M")).toBe("text ");
    expect(cleanSnippet("1⟧ a ⟦C2⟧ b ⟦R")).toBe(" a ⋯ b ");
  });
});

const hit = (block: string, snippet: string): SearchHit => ({
  doc_id: "d1",
  title: "Attention Is All You Need",
  section_id: "s2",
  block_id: block,
  section_heading: "Background",
  snippet,
});

const results = (hits: SearchHit[], total = hits.length): SearchResults => ({ total, hits });

describe("SearchPanel", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  const type = (value: string) =>
    fireEvent.change(screen.getByRole("searchbox", { name: "Tìm trong thư viện" }), {
      target: { value },
    });

  it("searches once after typing stops, marks the words, opens a hit", async () => {
    const one = hit("s2.b1", "Self-Attention, sometimes called intra-attention");
    const search = vi.fn(() => Promise.resolve(results([one], 3)));
    const onOpen = vi.fn();
    render(<SearchPanel search={search} onOpen={onOpen} />);
    type("att");
    type("attention ");
    expect(search).not.toHaveBeenCalled();
    await act(async () => {
      vi.advanceTimersByTime(SEARCH_DELAY_MS);
    });
    expect(search).toHaveBeenCalledTimes(1);
    expect(search).toHaveBeenCalledWith("attention");
    expect(screen.getByText("3 kết quả, hiện 1 đầu")).toBeTruthy();
    expect(screen.getByText("Attention Is All You Need · Background")).toBeTruthy();
    const marks = [...document.querySelectorAll("mark")].map((m) => m.textContent);
    expect(marks).toEqual(["Attention", "attention"]);
    fireEvent.click(screen.getByRole("button", { name: /Self-/ }));
    expect(onOpen).toHaveBeenCalledWith(one);
  });

  it("a late answer to an old query is ignored", async () => {
    let answerOld: (results: SearchResults) => void = () => {};
    const search = vi.fn((query: string) =>
      query === "old"
        ? new Promise<SearchResults>((resolve) => {
            answerOld = resolve;
          })
        : Promise.resolve(results([hit("s2.b2", "new text")])),
    );
    render(<SearchPanel search={search} onOpen={() => {}} />);
    type("old");
    await act(async () => {
      vi.advanceTimersByTime(SEARCH_DELAY_MS);
    });
    type("new");
    await act(async () => {
      vi.advanceTimersByTime(SEARCH_DELAY_MS);
    });
    await act(async () => answerOld(results([hit("s2.b9", "old text")])));
    expect(screen.getByText("text")).toBeTruthy();
    expect(screen.queryByText(/old/)).toBeNull();
  });

  it("an empty query shows nothing; no hits says so", async () => {
    const search = vi.fn(() => Promise.resolve(results([])));
    render(<SearchPanel search={search} onOpen={() => {}} />);
    type("   ");
    await act(async () => {
      vi.advanceTimersByTime(SEARCH_DELAY_MS);
    });
    expect(search).not.toHaveBeenCalled();
    type("zzz");
    await act(async () => {
      vi.advanceTimersByTime(SEARCH_DELAY_MS);
    });
    expect(screen.getByText("Không tìm thấy.")).toBeTruthy();
  });

  it("starts from the remembered query and hits, and reports changes", () => {
    const one = hit("s2.b1", "Self-Attention, sometimes called intra-attention");
    const onMemory = vi.fn();
    render(
      <SearchPanel
        search={vi.fn(() => new Promise<SearchResults>(() => {}))}
        onOpen={vi.fn()}
        memory={() => ({ query: "attention", found: { query: "attention", results: results([one]) } })}
        onMemory={onMemory}
      />,
    );
    const box = screen.getByRole("searchbox", { name: "Tìm trong thư viện" }) as HTMLInputElement;
    expect(box.value).toBe("attention");
    expect(screen.getByRole("button", { name: /Attention Is All You Need · Background/ })).toBeTruthy();
    type("attentionx");
    expect(onMemory).toHaveBeenLastCalledWith(expect.objectContaining({ query: "attentionx" }));
  });
});
