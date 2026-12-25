import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import type { PdfSpot, ProjectCompile, ProjectMeta, ReadEdits } from "../api/generated";
import { PdfPane, previewKind, type PdfPaneApi } from "./PdfPane";
import { stepZoom, zoomBy } from "./PdfView";
import { PDF_VIEW_KEY } from "./pdfPlace";
import type { Compile, CompileRun } from "./useCompile";

const render1 = vi.fn(() => ({ done: Promise.resolve(), cancel: vi.fn() }));
vi.mock("./pdfjs", () => ({
  loadPdf: vi.fn(() =>
    Promise.resolve({
      pageCount: 2,
      page: () => Promise.resolve({ width: 100, height: 140, render: render1, links: () => Promise.resolve([]) }),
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
    original: vi.fn().mockResolvedValue(new Uint8Array([2])),
    readBytes: vi.fn().mockResolvedValue(new Uint8Array([1])),
    texFound: vi.fn().mockResolvedValue(true),
    savePdf: vi.fn().mockResolvedValue(true),
    saveZip: vi.fn().mockResolvedValue(true),
    ...over,
  };
}

type Target = { spot: PdfSpot; seq: number };

/** A project in the paper's own layout. */
const translatedPaper: ProjectMeta = { ...project, source_doc: "arxiv:1", original_pdf: "compiled" };
const choice = (name: string) => screen.getByRole("radio", { name });

function mount(
  run: CompileRun,
  a = api(),
  extra: {
    viewing?: string | null;
    project?: ProjectMeta;
    syncTarget?: Target;
    onReadEdits?: (overwrite: string[]) => Promise<ReadEdits>;
  } = {},
) {
  const compile: Compile = { run, previewVersion: 0, compile: vi.fn() };
  const handlers = { onEngine: vi.fn(), onAuto: vi.fn(), onOpenAt: vi.fn(), onSettings: vi.fn(), onBack: vi.fn() };
  const pane = (syncTarget?: Target) => (
    <PdfPane
      api={a}
      project={extra.project ?? project}
      compile={compile}
      auto={false}
      viewing={extra.viewing ?? null}
      syncTarget={syncTarget}
      onReadEdits={extra.onReadEdits}
      {...handlers}
    />
  );
  const { rerender } = render(pane(extra.syncTarget));
  return { compile, handlers, api: a, jump: (to: Target) => rerender(pane(to)) };
}

describe("PdfPane", () => {
  beforeEach(() => {
    render1.mockClear();
    localStorage.clear();
  });

  it("has no switch for a project not made in a paper's layout", async () => {
    const { api: a } = mount({ status: "idle" });
    await screen.findByRole("img", { name: "Trang 1" });
    expect(screen.queryByRole("radio")).toBeNull();
    expect(a.original).not.toHaveBeenCalled();
  });

  it("shows the translation first, then the original beside it, and remembers that", async () => {
    const { api: a } = mount({ status: "idle" }, api(), { project: translatedPaper });
    await screen.findByRole("img", { name: "Trang 1" });
    expect(choice("Bản dịch").getAttribute("aria-checked")).toBe("true");
    expect(a.original).not.toHaveBeenCalled();

    fireEvent.click(choice("Song song"));
    const original = screen.getByRole("region", { name: "Bản gốc" });
    expect(await within(original).findByRole("img", { name: "Trang 2" })).toBeTruthy();
    const both = screen.getAllByRole("region").map((r) => r.getAttribute("aria-label"));
    expect(both).toEqual(["Bản gốc", "Bản dịch"]);
    // One toolbar row for the pane; each side has its own zoom, over its pages.
    expect(screen.getAllByRole("toolbar")).toHaveLength(1);
    expect(within(original).getAllByRole("group")).toHaveLength(1);
    expect(original.querySelector(".pdf-side-over")?.textContent).toContain("Bản gốc");
    expect(within(original).queryByRole("heading")).toBeNull();

    fireEvent.click(choice("Bản gốc"));
    expect(screen.queryByRole("region", { name: "Bản dịch" })).toBeNull();
    expect(a.original).toHaveBeenCalledTimes(1);

    cleanup();
    mount({ status: "idle" }, api(), { project: translatedPaper });
    expect(choice("Bản gốc").getAttribute("aria-checked")).toBe("true");
    cleanup();
    mount({ status: "idle" }, api(), { project: { ...translatedPaper, id: "other" } });
    expect(choice("Bản dịch").getAttribute("aria-checked")).toBe("true");
  });

  it("zooms each side on its own, with the buttons or Ctrl and the wheel", async () => {
    localStorage.setItem(PDF_VIEW_KEY, JSON.stringify({ paper: "both" }));
    mount({ status: "idle" }, api(), { project: translatedPaper });
    const original = screen.getByRole("region", { name: "Bản gốc" });
    const translated = screen.getByRole("region", { name: "Bản dịch" });
    await within(original).findByRole("img", { name: "Trang 2" });
    await within(translated).findByRole("img", { name: "Trang 2" });
    const percent = (side: HTMLElement) => within(side).getByRole("group").textContent ?? "";
    expect(percent(original)).toContain("100%");

    fireEvent.click(within(original).getByRole("button", { name: "Phóng to" }));
    expect(percent(original)).toContain("125%");
    expect(percent(translated)).toContain("100%");

    const pages = translated.querySelector<HTMLElement>(".pdf-pages");
    if (!pages) throw new Error("no pages");
    fireEvent.wheel(pages, { deltaY: -100 });
    fireEvent.mouseDown(pages, { button: 0, buttons: 1 });
    fireEvent.wheel(pages, { deltaY: -100, buttons: 1 });
    fireEvent.mouseUp(window);
    expect(percent(translated)).toContain("100%");
    fireEvent.wheel(pages, { deltaY: -100, ctrlKey: true });
    expect(percent(translated)).not.toContain("100%");
    expect(percent(original)).toContain("125%");
  });

  it("moves the pages while dragged with the left button", async () => {
    mount({ status: "idle" });
    await screen.findByRole("img", { name: "Trang 2" });
    const pages = document.querySelector<HTMLElement>(".pdf-pages");
    if (!pages) throw new Error("no pages");
    pages.scrollTop = 200;
    pages.scrollLeft = 50;
    fireEvent.mouseDown(pages, { button: 0, buttons: 1, clientX: 100, clientY: 100 });
    expect(pages.dataset.dragging).toBe("true");
    fireEvent.mouseMove(window, { buttons: 1, clientX: 80, clientY: 40 });
    expect(pages.scrollTop).toBe(260);
    expect(pages.scrollLeft).toBe(70);
    fireEvent.mouseUp(window);
    expect(pages.dataset.dragging).toBeUndefined();
    fireEvent.mouseMove(window, { buttons: 0, clientX: 0, clientY: 0 });
    expect(pages.scrollTop).toBe(260);
  });

  it("scrolls both to the same page until unlinked", async () => {
    localStorage.setItem(PDF_VIEW_KEY, JSON.stringify({ paper: "both" }));
    mount({ status: "idle" }, api(), { project: translatedPaper });
    const boxes = await Promise.all(
      // The original's pages are shorter than the translation's.
      [["Bản gốc", 100] as const, ["Bản dịch", 200] as const].map(async ([name, height]) => {
        const side = screen.getByRole("region", { name });
        await within(side).findByRole("img", { name: "Trang 2" });
        side.querySelectorAll<HTMLElement>("[data-page]").forEach((page, i) => {
          Object.defineProperty(page, "offsetHeight", { value: height });
          Object.defineProperty(page, "offsetTop", { value: i * height });
        });
        const box = side.querySelector<HTMLElement>(".pdf-pages");
        if (!box) throw new Error("no pages");
        return box;
      }),
    );
    const [original, translated] = boxes as [HTMLElement, HTMLElement];
    const scroll = (el: HTMLElement, top: number) => {
      el.scrollTop = top;
      fireEvent.scroll(el);
    };
    scroll(translated, 300); // halfway down page 2
    expect(original.scrollTop).toBe(150);
    fireEvent.scroll(original); // the event of that move must not push the other back
    expect(translated.scrollTop).toBe(300);
    scroll(original, 50);
    expect(translated.scrollTop).toBe(100);
    fireEvent.scroll(translated);

    fireEvent.click(screen.getByRole("button", { name: "Cuộn cùng nhau" }));
    scroll(translated, 300);
    expect(original.scrollTop).toBe(50);
    fireEvent.click(screen.getByRole("button", { name: "Cuộn cùng nhau" }));
    expect(original.scrollTop).toBe(150);
  });

  it("says why there is no original, and tries again", async () => {
    const original = vi.fn().mockRejectedValueOnce("does_not_compile").mockResolvedValue(new Uint8Array([2]));
    mount({ status: "idle" }, api({ original }), { project: translatedPaper });
    fireEvent.click(choice("Bản gốc"));
    expect(await screen.findByText("Không có bản gốc")).toBeTruthy();
    expect(screen.getByText(/không biên dịch được trên máy này/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Thử lại" }));
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
    expect(original).toHaveBeenCalledTimes(2);
  });

  it("brings the translation back for a jump from the source", async () => {
    const { jump } = mount({ status: "idle" }, api(), { project: translatedPaper });
    fireEvent.click(choice("Bản gốc"));
    const spot: PdfSpot = { page: 1, x: 0, y: 0, h: 0, v: 20, width: 10, height: 10 };
    jump({ spot, seq: 1 });
    expect(choice("Bản dịch").getAttribute("aria-checked")).toBe("true");
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
  });

  it("shows the preview's pages and compiles on the button", async () => {
    const { compile } = mount({ status: "idle" });
    expect(await screen.findByRole("img", { name: "Trang 2" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Biên dịch/ }));
    expect(compile.compile).toHaveBeenCalledTimes(1);
  });

  it("keeps the last good PDF after a failed compile, with the log", async () => {
    const { handlers } = mount({ status: "done", result: failed });
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe(
      "Biên dịch có lỗi · 2.3 giây Đang hiện bản PDF tốt gần nhất.",
    );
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
    fireEvent.click(screen.getByRole("button", { name: "Lưu" }));
    expect((screen.getByRole("menuitem", { name: "PDF" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("menuitem", { name: "PDF và mã nguồn (.zip)" }) as HTMLButtonElement).disabled).toBe(false);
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
    fireEvent.click(screen.getByRole("button", { name: "Lưu" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "PDF" }));
    expect(a.savePdf).toHaveBeenCalledWith("paper", "Paper.pdf");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("saves the project as a zip with its sources", async () => {
    const { api: a } = mount({ status: "idle" });
    await screen.findByRole("img", { name: "Trang 1" });
    fireEvent.click(screen.getByRole("button", { name: "Lưu" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "PDF và mã nguồn (.zip)" }));
    expect(a.saveZip).toHaveBeenCalledWith("paper", "Paper.zip");
  });

  it("says when the zip could not be saved", async () => {
    mount({ status: "idle" }, api({ saveZip: vi.fn().mockRejectedValue("disk full") }));
    await screen.findByRole("img", { name: "Trang 1" });
    fireEvent.click(screen.getByRole("button", { name: "Lưu" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "PDF và mã nguồn (.zip)" }));
    expect((await screen.findByRole("alert")).textContent).toContain("disk full");
  });

  it("hides the compile log from its toggle, and remembers it", async () => {
    mount({ status: "done", result: { ...failed, status: "success", messages: [] } });
    const toggle = screen.getByRole("button", { name: "Thông báo biên dịch" });
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("region", { name: "Thông báo biên dịch" })).toBeTruthy();
    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    expect(screen.queryByRole("region", { name: "Thông báo biên dịch" })).toBeNull();
    cleanup();
    mount({ status: "done", result: { ...failed, status: "success", messages: [] } });
    expect(screen.queryByRole("region", { name: "Thông báo biên dịch" })).toBeNull();
  });

  it("opens a hidden log for a compile with errors", () => {
    localStorage.setItem("paperz.compileLog", "0");
    mount({ status: "done", result: failed });
    expect(screen.getByRole("region", { name: "Thông báo biên dịch" })).toBeTruthy();
    expect(localStorage.getItem("paperz.compileLog")).toBe("0");
  });

  it("cannot show a log before the first compile", () => {
    mount({ status: "idle" });
    expect((screen.getByRole("button", { name: "Thông báo biên dịch" }) as HTMLButtonElement).disabled).toBe(true);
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

  it("shows a finished compile as a mark, its words in the status", async () => {
    mount({ status: "done", result: { ...failed, status: "success", millis: 2000, messages: [] } });
    await screen.findByRole("img", { name: "Trang 1" });
    expect(screen.getByRole("status").textContent).toBe("Biên dịch xong · 2.0 giây");
    expect(document.querySelector(".compile-status")).toBeNull();
    expect(screen.getAllByRole("toolbar")).toHaveLength(1);
  });

  it("keeps its toolbar with nothing compiled yet", async () => {
    const { compile } = mount({ status: "idle" }, api({ preview: vi.fn().mockResolvedValue(null) }));
    await screen.findByText("Chưa có bản PDF. Bấm Biên dịch hoặc Ctrl+Enter.");
    fireEvent.click(screen.getByRole("button", { name: "Biên dịch" }));
    expect(compile.compile).toHaveBeenCalledTimes(1);
  });

  it("saves the edits in main.tex, and says what it could not save", async () => {
    const onReadEdits = vi
      .fn<(overwrite: string[]) => Promise<ReadEdits>>()
      .mockResolvedValueOnce({
        saved: ["s1.b1"],
        unchanged: 3,
        conflicts: [{ id: "s1.b2", current: "Của bạn", edited: "Trong main.tex" }],
        rejected: [{ id: "s1.b3", line: 12, problem: { kind: "unreadable", problem: { kind: "command", found: "\\foo" } } }],
      })
      .mockResolvedValueOnce({ saved: ["s1.b2"], unchanged: 4, conflicts: [], rejected: [] });
    const { handlers } = mount({ status: "idle" }, api(), { project: translatedPaper, onReadEdits });
    await screen.findByRole("img", { name: "Trang 1" });
    fireEvent.click(screen.getByRole("button", { name: "Lưu chỗ sửa trong main.tex làm bản dịch" }));
    expect(onReadEdits).toHaveBeenCalledWith([]);
    expect(await screen.findByText("Đã lưu 1 đoạn sửa làm bản dịch của bạn.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /s1\.b3, dòng 12: không giữ được \\foo/ }));
    expect(handlers.onOpenAt).toHaveBeenCalledWith("main.tex", 12);
    fireEvent.click(screen.getByRole("button", { name: "Thay bằng bản trong main.tex" }));
    expect(onReadEdits).toHaveBeenLastCalledWith(["s1.b2"]);
    expect(await screen.findByText("Đã lưu 1 đoạn sửa làm bản dịch của bạn.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Thay bằng bản trong main.tex" })).toBeNull();
  });

  it("has no button to read main.tex back for other projects, and words its errors", async () => {
    mount({ status: "idle" });
    await screen.findByRole("img", { name: "Trang 1" });
    expect(screen.queryByRole("button", { name: "Lưu chỗ sửa trong main.tex làm bản dịch" })).toBeNull();
    cleanup();
    const onReadEdits = vi.fn().mockRejectedValue("main_twice:s1.b4");
    mount({ status: "idle" }, api(), { project: translatedPaper, onReadEdits });
    await screen.findByRole("img", { name: "Trang 1" });
    fireEvent.click(screen.getByRole("button", { name: "Lưu chỗ sửa trong main.tex làm bản dịch" }));
    expect((await screen.findByRole("alert")).textContent).toBe("main.tex có chữ của s1.b4 hai lần.");
  });

  it("turns auto compile on from its toggle", () => {
    const { handlers } = mount({ status: "idle" });
    const toggle = screen.getByRole("button", { name: "Tự biên dịch" });
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(toggle);
    expect(handlers.onAuto).toHaveBeenCalledWith(true);
  });
});

describe("previewKind and zoom", () => {
  it("knows images and PDFs", () => {
    expect(previewKind("a/b.PNG")).toBe("image");
    expect(previewKind("x.pdf")).toBe("pdf");
    expect(previewKind("main.tex")).toBeNull();
    expect(previewKind("Makefile")).toBeNull();
  });

  it("zooms by a factor within bounds", () => {
    expect(zoomBy(1, 1.1)).toBe(1.1);
    expect(zoomBy(2.9, 2)).toBe(3);
    expect(zoomBy(0.6, 0.1)).toBe(0.5);
  });

  it("steps zoom within bounds", () => {
    expect(stepZoom(1, 1)).toBe(1.25);
    expect(stepZoom(1.1, -1)).toBe(1);
    expect(stepZoom(3, 1)).toBe(3);
    expect(stepZoom(0.5, -1)).toBe(0.5);
  });
});
