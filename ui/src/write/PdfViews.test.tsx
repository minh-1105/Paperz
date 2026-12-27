import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { PdfViews } from "./PdfViews";

vi.mock("./pdfjs", () => ({
  loadPdf: vi.fn(() =>
    Promise.resolve({
      pageCount: 2,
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

const bytes = new Uint8Array([1]);

function mount(pageLinked: boolean) {
  render(
    <PdfViews
      view="both"
      onView={vi.fn()}
      translated={bytes}
      empty={null}
      original={{ status: "done", value: bytes }}
      onRetry={vi.fn()}
      pageLinked={pageLinked}
    />,
  );
}

/** Both sides' scrolling boxes, their pages laid out 100 px high. */
function boxes() {
  return Promise.all(
    ["Bản gốc", "Bản dịch"].map(async (name) => {
      const side = screen.getByRole("region", { name });
      await within(side).findByRole("img", { name: "Trang 2" });
      side.querySelectorAll<HTMLElement>("[data-page]").forEach((page, i) => {
        Object.defineProperty(page, "offsetHeight", { value: 100 });
        Object.defineProperty(page, "offsetTop", { value: i * 100 });
      });
      const box = side.querySelector<HTMLElement>(".pdf-pages");
      if (!box) throw new Error("no pages");
      return box;
    }),
  );
}

describe("PdfViews", () => {
  it("never scrolls the two sides together without page linking", async () => {
    mount(false);
    const [original, translated] = (await boxes()) as [HTMLElement, HTMLElement];
    expect(screen.queryByRole("button", { name: "Cuộn cùng nhau" })).toBeNull();
    translated.scrollTop = 150;
    fireEvent.scroll(translated);
    expect(original.scrollTop).toBe(0);
    original.scrollTop = 50;
    fireEvent.scroll(original);
    expect(translated.scrollTop).toBe(150);
  });

  it("links them by page otherwise", async () => {
    mount(true);
    const [original, translated] = (await boxes()) as [HTMLElement, HTMLElement];
    expect(screen.getByRole("button", { name: "Cuộn cùng nhau" })).toBeTruthy();
    translated.scrollTop = 150;
    fireEvent.scroll(translated);
    expect(original.scrollTop).toBe(150);
  });
});
