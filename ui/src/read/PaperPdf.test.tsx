import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { ProjectMeta } from "../api/generated";
import { PaperPdf } from "./PaperPdf";

vi.mock("../write/pdfjs", () => ({
  loadPdf: vi.fn(() =>
    Promise.resolve({
      pageCount: 1,
      page: () =>
        Promise.resolve({
          width: 100,
          height: 140,
          render: () => ({ done: Promise.resolve(), cancel: vi.fn() }),
          links: () => Promise.resolve([]),
        }),
      outline: () => Promise.resolve([]),
      resolve: () => Promise.resolve(null),
      destroy: vi.fn(),
    }),
  ),
}));

const project: ProjectMeta = {
  id: "paper",
  name: "Paper",
  created_at: "2026-12-16T00:00:00.000Z",
  main_file: "main.tex",
  engine: "xe_latex",
  source_doc: "arxiv:1",
  original_pdf: "compiled",
};

function mount(over: Partial<Parameters<typeof PaperPdf>[0]> = {}) {
  const props = {
    api: {
      preview: vi.fn().mockResolvedValue(new Uint8Array([1])),
      original: vi.fn().mockResolvedValue(new Uint8Array([2])),
      paper: vi.fn().mockResolvedValue(new Uint8Array([3])),
    },
    docId: "arxiv:1",
    project,
    view: "translated" as const,
    onView: vi.fn(),
    onExport: vi.fn(),
    onOpenProject: vi.fn(),
    ...over,
  };
  render(<PaperPdf {...props} />);
  return props;
}

describe("PaperPdf", () => {
  it("has one toolbar, with when the PDF was made as its status", async () => {
    mount();
    await screen.findByRole("img", { name: "Trang 1" });
    expect(screen.getAllByRole("toolbar")).toHaveLength(1);
    expect(screen.getByRole("status").textContent).toMatch(/^PDF dịch tạo lúc/);
  });

  it("exports again and opens the project from its buttons", async () => {
    const props = mount();
    await screen.findByRole("img", { name: "Trang 1" });
    fireEvent.click(screen.getByRole("button", { name: "Xuất lại" }));
    expect(props.onExport).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Mở LaTeX" }));
    expect(props.onOpenProject).toHaveBeenCalledWith(project);
  });

  it("shows a running translation's progress in words", async () => {
    mount({ status: "Đang dịch 3/10", running: true });
    await screen.findByRole("img", { name: "Trang 1" });
    expect(screen.getByRole("status").textContent).toBe("Đang dịch 3/10");
    expect(document.querySelector(".status-text")?.textContent).toBe("Đang dịch 3/10");
  });

  it("shows the paper's own PDF before there is a translated one", async () => {
    const props = mount({ project: null, view: "both" });
    await screen.findByRole("img", { name: "Trang 1" });
    expect(props.api.paper).toHaveBeenCalledWith("arxiv:1");
    expect(screen.getByText("Bài này chưa có PDF dịch")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Xuất PDF dịch" }));
    expect(props.onExport).toHaveBeenCalled();
  });

  it("says there is no PDF for a paper from LaTeX source", async () => {
    mount({
      project: null,
      api: {
        preview: vi.fn(),
        original: vi.fn(),
        paper: vi.fn().mockResolvedValue(null),
      },
    });
    expect(await screen.findByText("Bài này chưa có PDF dịch")).toBeTruthy();
    expect(screen.queryByRole("toolbar")).toBeNull();
  });
});
