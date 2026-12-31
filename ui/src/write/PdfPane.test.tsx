import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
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
    existing: vi.fn().mockResolvedValue(null),
    saveToFolder: vi.fn().mockResolvedValue("main.pdf"),
    rebuildOriginal: vi.fn().mockResolvedValue(new Uint8Array([3])),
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
    onChooseAgain?: () => Promise<boolean>;
  } = {},
) {
  const compile: Compile = { run, previewVersion: 0, compile: vi.fn() };
  const handlers = { onEngine: vi.fn(), onAuto: vi.fn(), onOpenAt: vi.fn(), onSettings: vi.fn(), onBack: vi.fn() };
  const pane = (syncTarget?: Target, now: Compile = compile, meta = extra.project ?? project) => (
    <PdfPane
      api={a}
      project={meta}
      compile={now}
      auto={false}
      viewing={extra.viewing ?? null}
      syncTarget={syncTarget}
      onReadEdits={extra.onReadEdits}
      onChooseAgain={extra.onChooseAgain}
      {...handlers}
    />
  );
  const { rerender } = render(pane(extra.syncTarget));
  return {
    compile,
    handlers,
    api: a,
    jump: (to: Target) => rerender(pane(to)),
    /** The project as it is after being opened again. */
    reopened: (meta: ProjectMeta) => rerender(pane(extra.syncTarget, compile, meta)),
    /** A compile that ended since: its answer and the new preview version. */
    compiled: (next: CompileRun, previewVersion: number) =>
      rerender(pane(extra.syncTarget, { ...compile, run: next, previewVersion })),
  };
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

  it("changes the engine from the compile options, which then close", () => {
    const { handlers } = mount({ status: "idle" });
    const options = screen.getByRole("button", { name: "Tùy chọn biên dịch" });
    fireEvent.click(options);
    const menu = screen.getByRole("menu", { name: "Tùy chọn biên dịch" });
    expect(within(menu).getByRole("menuitemradio", { name: "XeLaTeX" }).getAttribute("aria-checked")).toBe("true");
    expect(within(menu).getByRole("menuitemradio", { name: "pdfLaTeX" }).getAttribute("aria-checked")).toBe("false");
    fireEvent.click(within(menu).getByRole("menuitemradio", { name: "pdfLaTeX" }));
    expect(handlers.onEngine).toHaveBeenCalledWith("pdf_latex");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(options);
  });

  it("has no engine select in the row", () => {
    mount({ status: "idle" });
    expect(screen.queryByRole("combobox", { name: "Bộ biên dịch" })).toBeNull();
  });

  it("starts the row with compile and its state, the PDF's own controls after them", async () => {
    mount({ status: "done", result: { ...failed, status: "success", messages: [] } }, api(), {
      project: translatedPaper,
    });
    await screen.findAllByRole("img", { name: "Trang 1" });
    const bar = screen.getByRole("toolbar", { name: "Công cụ PDF" });
    const compile = within(bar).getByRole("button", { name: "Biên dịch" });
    const state = within(bar).getByRole("button", { name: /^Thông báo biên dịch/ });
    const views = within(bar).getByRole("radiogroup", { name: "Bản PDF đang xem" });
    const save = within(bar).getByRole("button", { name: "Lưu" });
    const before = (a: Element, b: Element) =>
      Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(before(compile, state)).toBe(true);
    expect(before(state, views)).toBe(true);
    expect(before(views, save)).toBe(true);
    const spacer = bar.querySelector(".spacer") as Element;
    expect(before(spacer, views)).toBe(true);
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
    const toggle = screen.getByRole("button", { name: "Thông báo biên dịch: Biên dịch xong · 2.3 giây" });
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

  it("has no log toggle before the first compile", () => {
    mount({ status: "idle" });
    expect(screen.queryByRole("button", { name: /Thông báo biên dịch/ })).toBeNull();
  });

  it("toggles the last compile's log from the state while compiling again", () => {
    localStorage.setItem("paperz.compileLog", "0");
    mount({ status: "running", last: { ...failed, status: "success", messages: [] } });
    fireEvent.click(screen.getByRole("button", { name: "Thông báo biên dịch: Đang biên dịch…" }));
    expect(screen.getByRole("region", { name: "Thông báo biên dịch" })).toBeTruthy();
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

  it("turns auto compile on from the compile options", () => {
    const { handlers } = mount({ status: "idle" });
    expect(screen.queryByRole("button", { name: "Tự biên dịch" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Tùy chọn biên dịch" }));
    const auto = screen.getByRole("menuitemcheckbox", { name: "Tự biên dịch" });
    expect(auto.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(auto);
    expect(handlers.onAuto).toHaveBeenCalledWith(true);
    expect(screen.queryByRole("menu")).toBeNull();
  });
});

/** A folder project with its original beside it. */
const pair: ProjectMeta = {
  ...project,
  folder: "D:\\paper\\VI",
  original_pdf: "disk",
  disk_original: { tex: "D:\\paper\\EN\\main.tex" },
};
const ok: ProjectCompile = { ...failed, status: "success", messages: [] };
const item = (name: string) => screen.getByRole("menuitem", { name }) as HTMLButtonElement;
const openSave = () => fireEvent.click(screen.getByRole("button", { name: "Lưu" }));
const note = "PDF có sẵn, chưa biên dịch";

describe("PdfPane with a folder project", () => {
  beforeEach(() => localStorage.clear());

  it("shows the folder's PDF until a compile makes a preview", async () => {
    const preview = vi.fn().mockResolvedValueOnce(null).mockResolvedValue(new Uint8Array([9]));
    const existing = vi.fn().mockResolvedValue(new Uint8Array([8]));
    const { compiled } = mount({ status: "idle" }, api({ preview, existing }), {
      project: { ...project, folder: "D:\\paper", use_existing_pdf: true },
    });
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
    expect(screen.getByText(note)).toBeTruthy();
    expect(existing).toHaveBeenCalledWith("paper");
    expect(screen.queryByText(/Chưa có bản PDF/)).toBeNull();
    openSave();
    expect(item("PDF").disabled).toBe(true);
    openSave();

    compiled({ status: "done", result: ok }, 1);
    await vi.waitFor(() => expect(screen.queryByText(note)).toBeNull());
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
    openSave();
    expect(item("PDF").disabled).toBe(false);
  });

  it("does not ask for the folder's PDF unless the project uses it", async () => {
    const { api: a } = mount({ status: "idle" }, api({ preview: vi.fn().mockResolvedValue(null) }), {
      project: { ...project, folder: "D:\\paper" },
    });
    await screen.findByText("Chưa có bản PDF. Bấm Biên dịch hoặc Ctrl+Enter.");
    expect(a.existing).not.toHaveBeenCalled();
    expect(screen.queryByText(note)).toBeNull();
  });

  it("has no link toggle for a disk original", async () => {
    localStorage.setItem(PDF_VIEW_KEY, JSON.stringify({ paper: "both" }));
    mount({ status: "idle" }, api(), { project: pair });
    await screen.findByRole("region", { name: "Bản gốc" });
    expect(screen.queryByRole("button", { name: "Cuộn cùng nhau" })).toBeNull();
  });

  it("offers saving into the folder only after a good compile", async () => {
    mount({ status: "done", result: failed }, api(), { project: pair });
    await screen.findByRole("img", { name: "Trang 1" });
    openSave();
    expect(item("Lưu vào thư mục").disabled).toBe(true);
    expect(item("PDF").disabled).toBe(false);
    cleanup();
    mount({ status: "running", last: ok }, api(), { project: pair });
    openSave();
    expect(item("Lưu vào thư mục").disabled).toBe(true);
    cleanup();
    mount({ status: "idle" });
    openSave();
    expect(screen.queryByRole("menuitem", { name: "Lưu vào thư mục" })).toBeNull();
  });

  it("saves into the folder and says which file it wrote", async () => {
    const { api: a, compiled } = mount({ status: "done", result: ok }, api({
      saveToFolder: vi.fn().mockResolvedValue("sub/paper.pdf"),
    }), { project: pair });
    openSave();
    fireEvent.click(item("Lưu vào thư mục"));
    expect(a.saveToFolder).toHaveBeenCalledWith("paper");
    expect(await screen.findByText("Đã lưu paper.pdf vào thư mục.")).toBeTruthy();
    expect(screen.queryByRole("menu")).toBeNull();
    compiled({ status: "running", last: ok }, 0);
    expect(screen.queryByText("Đã lưu paper.pdf vào thư mục.")).toBeNull();
  });

  it("says why it could not save into the folder", async () => {
    mount({ status: "done", result: ok }, api({ saveToFolder: vi.fn().mockRejectedValue("read_only") }), {
      project: pair,
    });
    openSave();
    fireEvent.click(item("Lưu vào thư mục"));
    expect((await screen.findByRole("alert")).textContent).toContain("chỉ đọc");
  });

  it("builds the original again and shows that build", async () => {
    let finish: (bytes: Uint8Array) => void = () => {};
    const rebuildOriginal = vi.fn(() => new Promise<Uint8Array>((resolve) => (finish = resolve)));
    const { api: a } = mount({ status: "idle" }, api({ rebuildOriginal }), { project: pair });
    expect(screen.queryByRole("button", { name: "Biên dịch lại bản gốc" })).toBeNull();
    fireEvent.click(choice("Bản gốc"));
    await screen.findByRole("img", { name: "Trang 1" });
    const rebuild = () => screen.getByRole("button", { name: "Biên dịch lại bản gốc" }) as HTMLButtonElement;
    fireEvent.click(rebuild());
    expect(rebuildOriginal).toHaveBeenCalledWith("paper");
    expect(rebuild().disabled).toBe(true);
    expect(screen.getByText("Đang chuẩn bị bản gốc…")).toBeTruthy();
    finish(new Uint8Array([3]));
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
    expect(rebuild().disabled).toBe(false);
    expect(a.original).toHaveBeenCalledTimes(1);
  });

  it("keeps quiet about a cancelled rebuild, and says why one failed", async () => {
    const rebuildOriginal = vi.fn().mockRejectedValueOnce("cancelled").mockRejectedValue("does_not_compile");
    mount({ status: "idle" }, api({ rebuildOriginal }), { project: pair });
    fireEvent.click(choice("Bản gốc"));
    await screen.findByRole("img", { name: "Trang 1" });
    const rebuild = () => screen.getByRole("button", { name: "Biên dịch lại bản gốc" }) as HTMLButtonElement;
    fireEvent.click(rebuild());
    await vi.waitFor(() => expect(rebuild().disabled).toBe(false));
    expect(screen.queryByText("Không có bản gốc")).toBeNull();
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
    fireEvent.click(rebuild());
    expect(await screen.findByText("Không có bản gốc")).toBeTruthy();
    expect(screen.getByText(/không biên dịch được trên máy này/)).toBeTruthy();
  });

  it("ignores a cancelled rebuild of the original chosen before", async () => {
    const answers: { resolve: (b: Uint8Array) => void; reject: (e: unknown) => void }[] = [];
    const rebuildOriginal = vi.fn(
      () => new Promise<Uint8Array>((resolve, reject) => answers.push({ resolve, reject })),
    );
    const { reopened } = mount({ status: "idle" }, api({ rebuildOriginal }), { project: pair });
    fireEvent.click(choice("Bản gốc"));
    await screen.findByRole("img", { name: "Trang 1" });
    const rebuild = () => screen.getByRole("button", { name: "Biên dịch lại bản gốc" }) as HTMLButtonElement;
    fireEvent.click(rebuild());
    reopened({ ...pair, disk_original: { tex: "D:\\paper\\EN2\\main.tex" } });
    await vi.waitFor(() => expect(rebuild().disabled).toBe(false));
    fireEvent.click(rebuild());
    await act(async () => answers[0]?.reject("cancelled"));
    expect(rebuild().disabled).toBe(true);
    await act(async () => answers[1]?.resolve(new Uint8Array([3])));
    expect(rebuild().disabled).toBe(false);
  });

  it("says there is nothing compiled to save when the preview is gone", async () => {
    mount({ status: "done", result: ok }, api({ saveToFolder: vi.fn().mockRejectedValue("not_found") }), {
      project: pair,
    });
    openSave();
    fireEvent.click(item("Lưu vào thư mục"));
    expect((await screen.findByRole("alert")).textContent).toBe("Chưa có bản PDF đã biên dịch để lưu.");
  });

  it("has no rebuild for a paper's original", async () => {
    mount({ status: "idle" }, api(), { project: translatedPaper });
    fireEvent.click(choice("Bản gốc"));
    await screen.findByRole("img", { name: "Trang 1" });
    expect(screen.queryByRole("button", { name: "Biên dịch lại bản gốc" })).toBeNull();
  });

  it("checks a pair's original again each time it is shown", async () => {
    const original = vi.fn().mockResolvedValue(new Uint8Array([2]));
    mount({ status: "idle" }, api({ original }), { project: pair });
    fireEvent.click(choice("Bản gốc"));
    await screen.findByRole("img", { name: "Trang 1" });
    expect(original).toHaveBeenCalledTimes(1);
    fireEvent.click(choice("Song song"));
    fireEvent.click(choice("Bản dịch"));
    expect(original).toHaveBeenCalledTimes(1);
    fireEvent.click(choice("Song song"));
    await vi.waitFor(() => expect(original).toHaveBeenCalledTimes(2));
  });

  it("does not ask for the original again while it is still being made", async () => {
    const original = vi.fn(() => new Promise<Uint8Array>(() => {}));
    mount({ status: "idle" }, api({ original }), { project: pair });
    fireEvent.click(choice("Bản gốc"));
    fireEvent.click(choice("Bản dịch"));
    fireEvent.click(choice("Bản gốc"));
    fireEvent.click(choice("Bản dịch"));
    fireEvent.click(choice("Song song"));
    await act(() => Promise.resolve());
    expect(original).toHaveBeenCalledTimes(1);
  });

  it("says when the original's folder is too large to build", async () => {
    mount({ status: "idle" }, api({ original: vi.fn().mockRejectedValue("original_too_large") }), {
      project: pair,
    });
    fireEvent.click(choice("Bản gốc"));
    expect(await screen.findByText(/quá lớn/)).toBeTruthy();
  });

  it("asks for the folder again when the original is gone, then reads it again", async () => {
    const original = vi.fn().mockRejectedValueOnce("original_missing").mockResolvedValue(new Uint8Array([2]));
    const onChooseAgain = vi.fn().mockResolvedValue(true);
    mount({ status: "idle" }, api({ original }), { project: pair, onChooseAgain });
    fireEvent.click(choice("Bản gốc"));
    expect(await screen.findByText("Không tìm thấy bản gốc trên máy nữa.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Chọn lại…" }));
    expect(onChooseAgain).toHaveBeenCalled();
    expect(await screen.findByRole("img", { name: "Trang 1" })).toBeTruthy();
  });

  it("says why choosing again failed", async () => {
    const onChooseAgain = vi.fn().mockRejectedValue("no_tex");
    mount({ status: "idle" }, api({ original: vi.fn().mockRejectedValue("original_missing") }), {
      project: pair,
      onChooseAgain,
    });
    fireEvent.click(choice("Bản gốc"));
    fireEvent.click(await screen.findByRole("button", { name: "Chọn lại…" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Không tìm thấy file .tex");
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
