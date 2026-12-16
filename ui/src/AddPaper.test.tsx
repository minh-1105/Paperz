import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "./i18n";
import { AddPaper, isDoiOrPmcid, type Importers } from "./AddPaper";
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
    doi: () => Promise.reject(new Error("unused")),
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

  it("sends DOIs and PMCIDs to the DOI import", async () => {
    const doi = vi.fn(() => Promise.resolve(summary));
    const arxiv = vi.fn();
    render(<AddPaper importers={importers({ doi, arxiv })} onImported={() => {}} onOpen={() => {}} />);
    fireEvent.change(screen.getByPlaceholderText("1706.03762"), { target: { value: " PMC13624498 " } });
    await act(async () => {
      fireEvent.click(screen.getByText("Nhập"));
    });
    expect(doi).toHaveBeenCalledWith("PMC13624498", expect.any(Function));
    expect(arxiv).not.toHaveBeenCalled();
  });

  it("says when there is no open full text, with a link to an open copy", async () => {
    const doi = vi.fn(() => Promise.reject("no_full_text:https://example.org/paper"));
    render(<AddPaper importers={importers({ doi })} onImported={() => {}} onOpen={() => {}} />);
    fireEvent.change(screen.getByPlaceholderText("1706.03762"), { target: { value: "10.1000/closed" } });
    await act(async () => {
      fireEvent.click(screen.getByText("Nhập"));
    });
    expect(screen.getByText(/không có toàn văn mở.*https:\/\/example\.org\/paper/)).toBeTruthy();
  });

  it("asks to try again when a service is down", async () => {
    const doi = vi.fn(() => Promise.reject("service_unavailable:Europe PMC"));
    render(<AddPaper importers={importers({ doi })} onImported={() => {}} onOpen={() => {}} />);
    fireEvent.change(screen.getByPlaceholderText("1706.03762"), { target: { value: "PMC1" } });
    await act(async () => {
      fireEvent.click(screen.getByText("Nhập"));
    });
    expect(screen.getByText("Europe PMC đang không phản hồi. Hãy thử lại sau.")).toBeTruthy();
  });

  it("tells DOIs and PMCIDs from arXiv IDs", () => {
    for (const id of [
      "10.1371/journal.pone.0123456",
      "doi:10.1000/x",
      "https://doi.org/10.1000/x",
      "PMC123",
      "https://pmc.ncbi.nlm.nih.gov/articles/PMC123/",
      "https://europepmc.org/article/PMC/PMC123",
    ]) {
      expect(isDoiOrPmcid(id), id).toBe(true);
    }
    for (const id of ["1706.03762", "2401.00001v2", "https://arxiv.org/abs/1706.03762", "hep-th/9901001"]) {
      expect(isDoiOrPmcid(id), id).toBe(false);
    }
  });
});
