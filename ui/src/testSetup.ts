import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// Testing Library cleans up by itself only with vitest globals, which this project leaves off.
// The app's width is a wide window's unless a test narrows it (jsdom says 1024).
const setWidth = () =>
  Object.defineProperty(window, "innerWidth", { value: 1280, configurable: true, writable: true });
setWidth();
afterEach(() => {
  cleanup();
  setWidth();
});

// ProseMirror measures ranges to scroll the selection into view; jsdom has no layout.
const emptyRect = (): DOMRect => new DOMRect(0, 0, 0, 0);
const emptyRects = (): DOMRectList =>
  Object.assign([], { item: () => null }) as unknown as DOMRectList;
Range.prototype.getBoundingClientRect ??= emptyRect;
Range.prototype.getClientRects ??= emptyRects;
document.elementFromPoint ??= () => null;

// jsdom has no layout, so nothing ever resizes.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};
