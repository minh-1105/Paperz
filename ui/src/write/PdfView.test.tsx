import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { PdfSpot } from "../api/generated";
import { PdfView } from "./PdfView";

const renderPage = vi.fn(() => ({ done: Promise.resolve(), cancel: () => {} }));
vi.mock("./pdfjs", () => ({
  loadPdf: vi.fn(() =>
    Promise.resolve({
      pageCount: 2,
      page: () =>
        Promise.resolve({
          width: 600,
          height: 800,
          render: renderPage,
        }),
      destroy: () => {},
    }),
  ),
}));

const spot: PdfSpot = { page: 2, x: 100, y: 200, h: 90, v: 210, width: 300, height: 10 };

describe("PdfView", () => {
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
});
