import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { AssetContext, type AssetLoader, FigureView, cachedLoader, figureKind } from "./FigureView";

const render1 = vi.fn(() => ({ done: Promise.resolve(), cancel: () => {} }));
vi.mock("../write/pdfjs", () => ({
  loadPdf: vi.fn(() =>
    Promise.resolve({
      pageCount: 1,
      page: () => Promise.resolve({ width: 400, height: 300, render: render1 }),
      destroy: () => {},
    }),
  ),
}));

function withLoader(load: AssetLoader, asset: string | null) {
  return render(
    <AssetContext.Provider value={load}>
      <FigureView asset={asset} />
    </AssetContext.Provider>,
  );
}

describe("figureKind", () => {
  it("chooses by extension", () => {
    expect(figureKind("fig/plot.PDF")).toBe("pdf");
    expect(figureKind("a.eps")).toBe("postscript");
    expect(figureKind("a.ps")).toBe("postscript");
    expect(figureKind("a.png")).toBe("image");
    expect(figureKind("noext")).toBe("image");
  });
});

describe("cachedLoader", () => {
  it("fetches a figure once, and again after a failure", async () => {
    const load = vi
      .fn<AssetLoader>()
      .mockRejectedValueOnce(new Error("x"))
      .mockResolvedValue(new Uint8Array([1]));
    const cached = cachedLoader(load);
    await expect(cached("a.png")).rejects.toThrow("x");
    await cached("a.png");
    await cached("a.png");
    expect(load).toHaveBeenCalledTimes(2);
  });
});

describe("FigureView", () => {
  it("shows a box when there is no file", () => {
    render(<FigureView asset="a.png" />);
    expect(screen.getByText("Hình")).toBeTruthy();
  });

  it("says an EPS figure cannot be shown, without fetching it", () => {
    const load = vi.fn<AssetLoader>();
    withLoader(load, "fig.eps");
    expect(screen.getByText("Hình EPS/PS không hiển thị được ở đây")).toBeTruthy();
    expect(load).not.toHaveBeenCalled();
  });

  it("shows an image figure", async () => {
    URL.createObjectURL = vi.fn(() => "blob:fig");
    URL.revokeObjectURL = vi.fn();
    withLoader(() => Promise.resolve(new Uint8Array([1])), "fig/a.png");
    const img = await screen.findByRole("img", { name: "fig/a.png" });
    await vi.waitFor(() => expect(img.getAttribute("src")).toBe("blob:fig"));
  });

  it("draws the first page of a PDF figure", async () => {
    withLoader(() => Promise.resolve(new Uint8Array([1])), "plot.pdf");
    await screen.findByRole("img", { name: "plot.pdf" });
    await vi.waitFor(() => expect(render1).toHaveBeenCalled());
  });

  it("says when the file is missing", async () => {
    withLoader(() => Promise.reject(new Error("not_found")), "gone.png");
    expect(await screen.findByText("Không tìm thấy file hình")).toBeTruthy();
  });
});
