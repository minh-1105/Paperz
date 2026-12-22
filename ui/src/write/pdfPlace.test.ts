import { describe, expect, it } from "vitest";
import { anchorAt, scrollToAnchor } from "./pdfPlace";

/** A scrolled box with pages of `width` × `height`, 10 px apart, 20 px from the left. */
function box(width: number, height: number): HTMLElement {
  const el = document.createElement("div");
  for (let i = 0; i < 3; i++) {
    const page = document.createElement("div");
    page.dataset.page = String(i + 1);
    Object.defineProperty(page, "offsetTop", { value: i * (height + 10) });
    Object.defineProperty(page, "offsetLeft", { value: 20 });
    Object.defineProperty(page, "offsetWidth", { value: width });
    Object.defineProperty(page, "offsetHeight", { value: height });
    el.appendChild(page);
  }
  el.getBoundingClientRect = () => new DOMRect(100, 50, 400, 300);
  return el;
}

describe("anchorAt and scrollToAnchor", () => {
  it("keep the point under the pointer where it was through a zoom", () => {
    const before = box(200, 300);
    before.scrollTop = 250;
    // 40 px right of the box's edge and 100 px down: page 2 (310–610), 40 px into it.
    const anchor = anchorAt(before, 140, 150);
    expect(anchor).toEqual({ page: 2, fx: 0.1, fy: 40 / 300, vx: 40, vy: 100 });

    // Twice the size: the same point of page 2 is now 80 px into a page that starts at 610.
    const after = box(400, 600);
    if (!anchor) throw new Error("no anchor");
    scrollToAnchor(after, anchor);
    expect(after.scrollTop).toBeCloseTo(610 + 80 - 100);
  });

  it("has no anchor before there are pages", () => {
    const el = document.createElement("div");
    expect(anchorAt(el, 0, 0)).toBeNull();
  });
});
