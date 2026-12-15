import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import type { ProjectCompile, ProjectMeta } from "../api/generated";
import { PdfPane, previewKind, type PdfPaneApi } from "./PdfPane";
import { stepZoom } from "./PdfView";
import type { Compile, CompileRun } from "./useCompile";

const render1 = vi.fn(() => ({ done: Promise.resolve(), cancel: vi.fn() }));
vi.mock("./pdfjs", () => ({
  loadPdf: vi.fn(() =>
    Promise.resolve({
      pageCount: 2,
      page: () => Promise.resolve({ width: 100, height: 140, render: render1 }),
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
  source_doc: null,
};

const failed: ProjectCompile = {
  status: "failed",
  millis: 2300,
  preview: true,
  log: "log",
  messages: [{ severity: "error", file: "main.tex", line: 4, message: "Missing $ inserted." }],
};

function api(over: Partial<PdfPaneApi> = {}): PdfPaneApi {
  return {
    preview: vi.fn().mockResolvedValue(new Uint8Array([37, 80, 68, 70])),
    readBytes: vi.fn().mockResolvedValue(new Uint8Array([1])),
    texFound: vi.fn().mockResolvedValue(true),
    savePdf: vi.fn().mockResolvedValue(true),
    ...over,
  };
}

function mount(run: CompileRun, a = api(), extra: { viewing?: string | null } = {}) {
  const compile: Compile = { run, previewVersion: 0, compile: vi.fn() };
  const handlers = { onEngine: vi.fn(), onAuto: vi.fn(), onOpenAt: vi.fn(), onSettings: vi.fn(), onBack: vi.fn() };
  render(
    <PdfPane
      api={a}
      project={project}
      compile={compile}
      auto={false}
      viewing={extra.viewing ?? null}
      {...handlers}
    />,
  );
  return { compile, handlers, api: a };
}

describe("PdfPane", () => {
  beforeEach(() => render1.mockClear());

  it("shows the preview's pages and compiles on the button", async () => {
    const { compile } = mount({ status: "idle" });
    expect(await screen.findByRole("img", { name: "Trang 2" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Biên dịch/ }));
    expect(compile.compile).toHaveBeenCalledTimes(1);
  });

  it("keeps the last good PDF after a failed compile, with the log", async () => {
    const { handlers } = mount({ status: "done", result: failed });
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
    expect(screen.getByText(/Biên dịch có lỗi · 2.3 giây/)).toBeTruthy();
    expect(screen.getByText("Đang hiện bản PDF tốt gần nhất.")).toBeTruthy();
    fireEvent.click(screen.getByText("Missing $ inserted."));
    expect(handlers.onOpenAt).toHaveBeenCalledWith("main.tex", 4);
  });

  it("says when there is no TeX and opens Settings", async () => {
    const { handlers } = mount({ status: "idle" }, api({ texFound: vi.fn().mockResolvedValue(false), preview: vi.fn().mockResolvedValue(null) }));
    fireEvent.click(await screen.findByRole("button", { name: "Mở Cài đặt" }));
    expect(handlers.onSettings).toHaveBeenCalled();
    expect(screen.queryByText(/Chưa có bản PDF/)).toBeNull();
  });

  it("says how to start before the first compile", async () => {
    mount({ status: "idle" }, api({ preview: vi.fn().mockResolvedValue(null) }));
    expect(await screen.findByText("Chưa có bản PDF. Bấm Biên dịch hoặc Ctrl+Enter.")).toBeTruthy();
    expect((screen.getByRole("button", { name: /Lưu PDF/ }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("words error codes", () => {
    mount({ status: "error", code: "tool_missing:lualatex" });
    expect(screen.getByRole("alert").textContent).toContain("không có lualatex");
  });

  it("changes the engine", () => {
    const { handlers } = mount({ status: "idle" });
    fireEvent.change(screen.getByRole("combobox", { name: "Bộ biên dịch" }), { target: { value: "pdf_latex" } });
    expect(handlers.onEngine).toHaveBeenCalledWith("pdf_latex");
  });

  it("saves the PDF under the project's name", async () => {
    const { api: a } = mount({ status: "idle" });
    await screen.findByRole("img", { name: "Trang 1" });
    fireEvent.click(screen.getByRole("button", { name: /Lưu PDF/ }));
    expect(a.savePdf).toHaveBeenCalledWith("paper", "paper.pdf");
  });

  it("shows a project image, and goes back", async () => {
    const createObjectURL = vi.fn(() => "blob:x");
    Object.assign(URL, { createObjectURL, revokeObjectURL: vi.fn() });
    const { handlers, api: a } = mount({ status: "idle" }, api(), { viewing: "fig/plot.png" });
    expect(await screen.findByRole("img", { name: "fig/plot.png" })).toBeTruthy();
    expect(a.readBytes).toHaveBeenCalledWith("paper", "fig/plot.png");
    fireEvent.click(screen.getByRole("button", { name: /Về bản PDF/ }));
    expect(handlers.onBack).toHaveBeenCalled();
  });
});

describe("previewKind and zoom", () => {
  it("knows images and PDFs", () => {
    expect(previewKind("a/b.PNG")).toBe("image");
    expect(previewKind("x.pdf")).toBe("pdf");
    expect(previewKind("main.tex")).toBeNull();
    expect(previewKind("Makefile")).toBeNull();
  });

  it("steps zoom within bounds", () => {
    expect(stepZoom(1, 1)).toBe(1.25);
    expect(stepZoom(1.1, -1)).toBe(1);
    expect(stepZoom(3, 1)).toBe(3);
    expect(stepZoom(0.5, -1)).toBe(0.5);
  });
});
