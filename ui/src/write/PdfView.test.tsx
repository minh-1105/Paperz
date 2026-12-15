import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { PdfSpot } from "../api/generated";
import { PdfView } from "./PdfView";

vi.mock("./pdfjs", () => ({
  loadPdf: vi.fn(() =>
    Promise.resolve({
      pageCount: 2,
      page: () =>
        Promise.resolve({
          width: 600,
          height: 800,
          render: () => ({ done: Promise.resolve(), cancel: () => {} }),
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
});
