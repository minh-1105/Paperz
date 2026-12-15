import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "./i18n";
import type { PaperOverview, PaperSummary, SectionView } from "./api/generated";
import { App } from "./App";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    minimize: () => Promise.resolve(),
    toggleMaximize: () => Promise.resolve(),
    close: () => Promise.resolve(),
  }),
}));

const paper: PaperSummary = {
  doc_id: "d1",
  title: "Attention Is All You Need",
  authors: [],
  source_kind: "arxiv_latex",
  source_ref: "1706.03762",
  created_at: "2026-12-14T00:00:00Z",
  updated_at: "2026-12-14T00:00:00Z",
  translatable_blocks: 2,
  translated_blocks: 0,
  needs_review: 0,
};

const overview: PaperOverview = {
  doc_id: "d1",
  title: "Attention Is All You Need",
  authors: [],
  source: { kind: "arxiv_latex", ref: "1706.03762" },
  references: 0,
  sections: [
    { id: "s1", heading: "Introduction", level: 1, translatable_blocks: 1, translated_blocks: 0, needs_review: 0 },
    { id: "s2", heading: "Background", level: 1, translatable_blocks: 1, translated_blocks: 0, needs_review: 0 },
  ],
};

const view: SectionView = {
  doc_id: "d1",
  section_id: "s1",
  heading: "Introduction",
  level: 1,
  blocks: [{ block: { type: "paragraph", id: "s1.b1", text: "Recurrent models." } }],
  placeholders: {},
  placeholder_text: {},
};

vi.mock("./api/commands", () => ({
  listPapers: () => Promise.resolve([paper]),
  paperOverview: () => Promise.resolve(overview),
  sectionView: () => Promise.resolve(view),
  importArxiv: vi.fn(),
  importPdf: vi.fn(),
}));

const savedShell = () => JSON.parse(localStorage.getItem("paperz.shell") ?? "null");

beforeEach(() => {
  localStorage.clear();
});

describe("App", () => {
  it("the Contents panel lists the open paper's sections", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    fireEvent.click(await screen.findByText("Attention Is All You Need"));
    fireEvent.click(screen.getByRole("button", { name: "Mục lục" }));
    expect(await screen.findByRole("button", { name: "Background" })).toBeTruthy();
    expect(await screen.findByText("Recurrent models.")).toBeTruthy();
  });

  it("Ctrl+B hides and shows the side panel", async () => {
    render(<App />);
    expect(screen.getByRole("complementary", { name: "Mục lục" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(savedShell().panelOpen).toBe(false);
    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(screen.getByRole("complementary", { name: "Mục lục" })).toBeTruthy();
    expect(savedShell().panelOpen).toBe(true);
  });

  it("switching to Viết LaTeX shows Project files and the empty state; back shows Contents", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Viết LaTeX" }));
    expect(screen.getByRole("complementary", { name: "Tệp của dự án" })).toBeTruthy();
    expect(screen.getAllByText("Chưa có dự án LaTeX nào.").length).toBe(2);
    fireEvent.click(screen.getByRole("button", { name: "Đọc & dịch" }));
    expect(screen.getByRole("complementary", { name: "Mục lục" })).toBeTruthy();
  });

  it("Escape closes Add paper", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    fireEvent.click(screen.getByRole("button", { name: "Thêm paper" }));
    expect(screen.getByRole("heading", { name: "Thêm paper" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("heading", { name: "Thêm paper" })).toBeNull();
  });

  it("Escape with the Layout menu open closes only the menu", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    fireEvent.click(screen.getByRole("button", { name: "Thêm paper" }));
    fireEvent.click(screen.getByRole("button", { name: "Bố cục" }));
    expect(screen.getByRole("menu")).toBeTruthy();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(screen.getByRole("heading", { name: "Thêm paper" })).toBeTruthy();
  });

  it("a corrupted paperz.shell still renders the library", async () => {
    localStorage.setItem("paperz.shell", "{oops");
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Thư viện" }));
    expect(await screen.findByText("Attention Is All You Need")).toBeTruthy();
  });
});
