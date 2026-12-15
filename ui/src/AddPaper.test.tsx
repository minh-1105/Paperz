import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "./i18n";
import { AddPaper, type Importers } from "./AddPaper";
import type { ImportSummary, PageProgress } from "./api/generated";

const summary: ImportSummary = {
  doc_id: "doc",
  title: "A Paper",
  from_pdf: true,
  sections: 3,
  moved: 0,
  outdated: 2,
  warnings: ["Some text was garbled"],
};

function importers(overrides: Partial<Importers>): Importers {
  return {
    arxiv: () => Promise.reject(new Error("unused")),
    pdf: () => Promise.reject(new Error("unused")),
    pickPdf: () => Promise.resolve(null),
    ...overrides,
  };
}

describe("AddPaper", () => {
  it("imports from arXiv, shows pages, then the result", async () => {
    let finish: (s: ImportSummary) => void = () => {};
    let report: (p: PageProgress) => void = () => {};
    const arxiv = vi.fn((_id: string, onPages: (p: PageProgress) => void) => {
      report = onPages;
      return new Promise<ImportSummary>((resolve) => (finish = resolve));
    });
    const onImported = vi.fn();
    const onOpen = vi.fn();
    render(<AddPaper importers={importers({ arxiv })} onImported={onImported} onOpen={onOpen} />);

    fireEvent.change(screen.getByPlaceholderText("1706.03762"), { target: { value: " 2401.00001 " } });
    fireEvent.click(screen.getByText("Nhập"));
    expect(arxiv).toHaveBeenCalledWith("2401.00001", expect.any(Function));
    expect(screen.getByText("Đang nhập…")).toBeTruthy();

    act(() => report({ done: 2, total: 9 }));
    expect(screen.getByText("Đang đọc trang 2/9…")).toBeTruthy();

    await act(async () => finish(summary));
    expect(onImported).toHaveBeenCalledWith(summary);
    expect(screen.getByText("Đã thêm: A Paper")).toBeTruthy();
    expect(screen.getByText("2 bản dịch cũ được gác lại vì đoạn gốc đã đổi.")).toBeTruthy();
    fireEvent.click(screen.getByText("Mở paper"));
    expect(onOpen).toHaveBeenCalledWith("doc");
  });

  it("explains a missing PDF reader", async () => {
    const pdf = vi.fn(() => Promise.reject("pdf_parser_missing"));
    const pickPdf = () => Promise.resolve("C:/paper.pdf");
    render(<AddPaper importers={importers({ pdf, pickPdf })} onImported={() => {}} onOpen={() => {}} />);
    await act(async () => {
      fireEvent.click(screen.getByText("Chọn file PDF…"));
    });
    expect(pdf).toHaveBeenCalledWith("C:/paper.pdf", expect.any(Function));
    expect(screen.getByText(/Không tìm thấy chương trình đọc PDF/)).toBeTruthy();
  });

  it("does nothing when the file dialog is cancelled", async () => {
    const pdf = vi.fn();
    render(<AddPaper importers={importers({ pdf })} onImported={() => {}} onOpen={() => {}} />);
    await act(async () => {
      fireEvent.click(screen.getByText("Chọn file PDF…"));
    });
    expect(pdf).not.toHaveBeenCalled();
  });
});
