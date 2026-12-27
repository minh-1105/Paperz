import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import type { PdfSpot } from "../api/generated";
import { openLink } from "../api/commands";
import { PdfPages, PdfView, wheelFactor, zoomMoves, type PdfMemory } from "./PdfView";
import type { PdfLink, PdfOutlineItem } from "./pdfjs";

const renderPage = vi.fn(() => ({ done: Promise.resolve(), cancel: () => {} }));
const pdf = vi.hoisted(() => ({
  links: [] as PdfLink[],
  outline: [] as PdfOutlineItem[],
  resolve: vi.fn(() => Promise.resolve<{ page: number; top: number | null } | null>({ page: 2, top: 100 })),
}));
vi.mock("./pdfjs", () => ({
  loadPdf: vi.fn(() =>
    Promise.resolve({
      pageCount: 2,
      page: (n: number) =>
        Promise.resolve({
          width: 600,
          height: 800,
          render: renderPage,
          links: () => Promise.resolve(n === 1 ? pdf.links : []),
        }),
      outline: () => Promise.resolve(pdf.outline),
      resolve: pdf.resolve,
      destroy: () => {},
    }),
  ),
}));
vi.mock("../api/commands", () => ({ openLink: vi.fn(() => Promise.resolve()) }));

beforeEach(() => {
  pdf.links = [];
  pdf.outline = [];
  pdf.resolve.mockClear();
  vi.mocked(openLink).mockClear();
});

const spot: PdfSpot = { page: 2, x: 100, y: 200, h: 90, v: 210, width: 300, height: 10 };

describe("PdfView", () => {
  it("zooms with a touchpad pinch as far as the fingers spread, small steps adding up", async () => {
    const { container } = render(<PdfView bytes={new Uint8Array([1])} />);
    await screen.findByRole("img", { name: "Trang 1" });
    const pages = container.querySelector(".pdf-pages") as HTMLElement;
    expect(screen.getByRole("group", { name: "Thu phóng 100%" })).toBeTruthy();
    // A pinch: Ctrl in each event, none held on the keyboard; 40 steps of 0.5% each.
    for (let i = 0; i < 40; i++) {
      const prevented = !fireEvent.wheel(pages, { deltaY: -100 * Math.log(1.005), ctrlKey: true });
      expect(prevented).toBe(true);
    }
    expect(screen.getByRole("group", { name: "Thu phóng 122%" })).toBeTruthy();
  });

  it("stretches the pages while a pinch goes on, and draws them again once it stops", async () => {
    const { container } = render(<PdfView bytes={new Uint8Array([1])} />);
    await screen.findByRole("img", { name: "Trang 1" });
    await waitFor(() => expect(renderPage).toHaveBeenCalled());
    await act(() => Promise.resolve());
    const pages = container.querySelector(".pdf-pages") as HTMLElement;
    const before = renderPage.mock.calls.length;
    for (let i = 0; i < 10; i++) fireEvent.wheel(pages, { deltaY: -2, ctrlKey: true });
    const page = screen.getByRole("img", { name: "Trang 1" });
    expect(page.style.width).not.toBe("600px");
    expect(renderPage.mock.calls.length).toBe(before);
    await waitFor(() => expect(renderPage.mock.calls.length).toBeGreaterThan(before));
  });

  it("zooms by a wheel notch when Ctrl is held on the keyboard", async () => {
    const { container } = render(<PdfView bytes={new Uint8Array([1])} />);
    await screen.findByRole("img", { name: "Trang 1" });
    const pages = container.querySelector(".pdf-pages") as HTMLElement;
    fireEvent.keyDown(window, { key: "Control", ctrlKey: true });
    fireEvent.wheel(pages, { deltaY: -100, ctrlKey: true });
    expect(screen.getByRole("group", { name: "Thu phóng 120%" })).toBeTruthy();
    fireEvent.keyUp(window, { key: "Control", ctrlKey: false });
  });

  it("outlines a SyncTeX place on its page", async () => {
    render(<PdfView bytes={new Uint8Array([1])} target={{ spot, seq: 1 }} />);
    await screen.findByRole("img", { name: "Trang 2" });
    const mark = document.querySelector<HTMLElement>(".sync-mark");
    expect(mark?.closest("[data-page]")?.getAttribute("data-page")).toBe("2");
    expect(mark?.style.left).toBe("90px");
    expect(mark?.style.top).toBe("200px");
    expect(mark?.style.width).toBe("300px");
  });

  it("reports a double-click as a point on the page, in PDF points", async () => {
    const onPick = vi.fn();
    render(<PdfView bytes={new Uint8Array([1])} onPick={onPick} />);
    const page = await screen.findByRole("img", { name: "Trang 1" });
    fireEvent.doubleClick(page, { clientX: 40, clientY: 70 });
    expect(onPick).toHaveBeenCalledWith({ page: 1, x: 40, y: 70 });
  });

  it("draws the pages again when the pixel ratio changes (the interface was zoomed)", async () => {
    const changes: (() => void)[] = [];
    const matchMedia = vi.fn(() => ({
      addEventListener: (_: string, l: () => void) => changes.push(l),
      removeEventListener: () => {},
    }));
    vi.stubGlobal("matchMedia", matchMedia);
    render(<PdfView bytes={new Uint8Array([1])} />);
    await screen.findByRole("img", { name: "Trang 2" });
    const before = renderPage.mock.calls.length;
    expect(before).toBeGreaterThan(0);
    vi.stubGlobal("devicePixelRatio", 1.25);
    act(() => changes.forEach((l) => l()));
    expect(renderPage.mock.calls.length).toBeGreaterThan(before);
    vi.unstubAllGlobals();
  });

  it("puts a link over its box on the page and follows it to a place in the PDF", async () => {
    pdf.links = [{ x: 10, y: 20, width: 30, height: 12, dest: "sec:intro" }];
    render(<PdfView bytes={new Uint8Array([1])} />);
    const link = await screen.findByRole("link", { name: "Đi tới chỗ được liên kết" });
    expect(link.closest("[data-page]")?.getAttribute("data-page")).toBe("1");
    expect(link.style.left).toBe("10px");
    expect(link.style.top).toBe("20px");
    expect(link.style.width).toBe("30px");
    expect(screen.queryByRole("button", { name: "Quay lại chỗ trước" })).toBeNull();
    fireEvent.click(link);
    expect(pdf.resolve).toHaveBeenCalledWith("sec:intro");
    fireEvent.click(await screen.findByRole("button", { name: "Quay lại chỗ trước" }));
    expect(screen.queryByRole("button", { name: "Quay lại chỗ trước" })).toBeNull();
  });

  it("opens a web link outside the app, not in the PDF", async () => {
    pdf.links = [{ x: 0, y: 0, width: 50, height: 10, url: "https://arxiv.org/abs/1706.03762" }];
    render(<PdfView bytes={new Uint8Array([1])} />);
    fireEvent.click(await screen.findByRole("link", { name: "https://arxiv.org/abs/1706.03762" }));
    expect(openLink).toHaveBeenCalledWith("https://arxiv.org/abs/1706.03762");
    expect(pdf.resolve).not.toHaveBeenCalled();
  });

  it("does not follow a link at the end of a drag", async () => {
    pdf.links = [{ x: 0, y: 0, width: 50, height: 10, dest: [0] }];
    render(<PdfView bytes={new Uint8Array([1])} />);
    const link = await screen.findByRole("link", { name: "Đi tới chỗ được liên kết" });
    fireEvent.mouseDown(link, { button: 0, clientX: 10, clientY: 10 });
    fireEvent.mouseMove(window, { buttons: 1, clientX: 10, clientY: 60 });
    fireEvent.mouseUp(window);
    fireEvent.click(link);
    expect(pdf.resolve).not.toHaveBeenCalled();
  });

  it("lists the outline, nested, and goes to the entry picked", async () => {
    pdf.outline = [
      { title: "1 Introduction", dest: "s1", items: [{ title: "1.1 Background", dest: "s11", items: [] }] },
      { title: "2 Method", dest: "s2", items: [] },
    ];
    render(<PdfView bytes={new Uint8Array([1])} />);
    const toggle = await screen.findByRole("button", { name: "Mục lục" });
    expect(screen.queryByRole("navigation", { name: "Mục lục" })).toBeNull();
    fireEvent.click(toggle);
    const nav = screen.getByRole("navigation", { name: "Mục lục" });
    const background = screen.getByRole("button", { name: "1.1 Background" });
    expect(background.closest("ul")?.parentElement?.closest("li")?.textContent).toContain("1 Introduction");
    expect(nav).toBeTruthy();
    fireEvent.click(background);
    expect(pdf.resolve).toHaveBeenCalledWith("s11");
    expect(screen.queryByRole("navigation", { name: "Mục lục" })).toBeNull();
  });

  it("has no outline button for a PDF without one", async () => {
    render(<PdfView bytes={new Uint8Array([1])} />);
    await screen.findByRole("img", { name: "Trang 2" });
    await act(async () => {});
    expect(screen.queryByRole("button", { name: "Mục lục" })).toBeNull();
  });
});

describe("PdfPages with a jump", () => {
  const memory = () => ({ current: { place: null, seq: null } as PdfMemory });
  const pages = (props: Partial<Parameters<typeof PdfPages>[0]>, memoryRef: ReturnType<typeof memory>) => (
    <PdfPages bytes={bytes} zoom={1} memoryRef={memoryRef} {...props} />
  );
  const bytes = new Uint8Array([1]);

  beforeEach(() => {
    pdf.outline = [
      { title: "Exercises", dest: "e1", items: [{ title: "Exercises", dest: "e2", items: [] }] },
    ];
  });

  it("goes to the bookmark asked for, once per seq", async () => {
    const onJumpMissed = vi.fn();
    const ref = memory();
    const jump = { title: "exercises", nth: 1, seq: 1 };
    const { rerender } = render(pages({ jump, onJumpMissed }, ref));
    await vi.waitFor(() => expect(pdf.resolve).toHaveBeenCalledWith("e2"));
    rerender(pages({ jump: { ...jump }, onJumpMissed }, ref));
    await act(async () => {});
    expect(pdf.resolve).toHaveBeenCalledTimes(1);
    rerender(pages({ jump: { ...jump, seq: 2 }, onJumpMissed }, ref));
    await vi.waitFor(() => expect(pdf.resolve).toHaveBeenCalledTimes(2));
    expect(onJumpMissed).not.toHaveBeenCalled();
  });

  it("reports a title the outline does not have", async () => {
    const onJumpMissed = vi.fn();
    render(pages({ jump: { title: "method", nth: 0, seq: 1 }, onJumpMissed }, memory()));
    await vi.waitFor(() => expect(onJumpMissed).toHaveBeenCalledTimes(1));
    expect(pdf.resolve).not.toHaveBeenCalled();
  });
});

describe("wheel zoom", () => {
  it("follows a pinch's scale, and zooms about 20% for a wheel notch", () => {
    expect(wheelFactor(-100 * Math.log(2), true)).toBeCloseTo(2);
    expect(wheelFactor(100, false)).toBeCloseTo(0.835, 3);
    expect(wheelFactor(-100, false)).toBeCloseTo(1.197, 3);
  });

  it("moves nothing at the ends of the range", () => {
    expect(zoomMoves(3, 1.1)).toBe(false);
    expect(zoomMoves(3, 0.9)).toBe(true);
    expect(zoomMoves(0.5, 0.9)).toBe(false);
    expect(zoomMoves(1, 1)).toBe(false);
  });
});
