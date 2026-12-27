import { act, fireEvent, render, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const setZoom = vi.fn(() => Promise.resolve());
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ setZoom }) }));

import {
  UI_ZOOM_KEY,
  loadUiZoom,
  setUiZoom,
  stepUiZoom,
  usePageZoomGuard,
  useUiZoom,
  useZoomKeys,
  zoomKey,
} from "./uiZoom";

const key = (init: KeyboardEventInit) => new KeyboardEvent("keydown", init);

describe("interface zoom", () => {
  beforeEach(() => {
    localStorage.clear();
    setZoom.mockClear();
    act(() => setUiZoom(1));
    setZoom.mockClear();
  });

  it("steps through 80, 90, 100, 110 and 125 %, stopping at the ends", () => {
    expect(stepUiZoom(1, 1)).toBe(1.1);
    expect(stepUiZoom(1.1, 1)).toBe(1.25);
    expect(stepUiZoom(1.25, 1)).toBe(1.25);
    expect(stepUiZoom(1, -1)).toBe(0.9);
    expect(stepUiZoom(0.8, -1)).toBe(0.8);
  });

  it("loads a stored step, and 100 % for anything else", () => {
    expect(loadUiZoom()).toBe(1);
    localStorage.setItem(UI_ZOOM_KEY, "1.1");
    expect(loadUiZoom()).toBe(1.1);
    localStorage.setItem(UI_ZOOM_KEY, "7");
    expect(loadUiZoom()).toBe(1);
    localStorage.setItem(UI_ZOOM_KEY, "x");
    expect(loadUiZoom()).toBe(1);
  });

  it("reads Ctrl with = + - 0 and the number pad as zoom keys", () => {
    expect(zoomKey(key({ key: "=", ctrlKey: true }))).toBe(1);
    expect(zoomKey(key({ key: "+", ctrlKey: true, shiftKey: true }))).toBe(1);
    expect(zoomKey(key({ key: "-", ctrlKey: true }))).toBe(-1);
    expect(zoomKey(key({ key: "0", ctrlKey: true }))).toBe(0);
    expect(zoomKey(key({ key: "+", code: "NumpadAdd", ctrlKey: true }))).toBe(1);
    expect(zoomKey(key({ key: "-", code: "NumpadSubtract", metaKey: true }))).toBe(-1);
    expect(zoomKey(key({ key: "-" }))).toBeNull();
    expect(zoomKey(key({ key: "-", ctrlKey: true, altKey: true }))).toBeNull();
    expect(zoomKey(key({ key: "s", ctrlKey: true }))).toBeNull();
  });

  it("applies and remembers a zoom, and tells every user of it", () => {
    const { result } = renderHook(() => useUiZoom());
    act(() => result.current.set(1.25));
    expect(result.current.zoom).toBe(1.25);
    expect(setZoom).toHaveBeenCalledWith(1.25);
    expect(localStorage.getItem(UI_ZOOM_KEY)).toBe("1.25");
  });

  it("zooms from the keys even while typing, without typing them", () => {
    function Keys() {
      useZoomKeys();
      return <textarea aria-label="t" />;
    }
    const { getByLabelText } = render(<Keys />);
    const field = getByLabelText("t");
    field.focus();
    const typed = fireEvent.keyDown(field, { key: "-", ctrlKey: true });
    expect(typed).toBe(false);
    expect(setZoom).toHaveBeenLastCalledWith(0.9);
    fireEvent.keyDown(field, { key: "0", ctrlKey: true });
    expect(setZoom).toHaveBeenLastCalledWith(1);
    expect(fireEvent.keyDown(field, { key: "s", ctrlKey: true })).toBe(true);
  });
});

describe("page zoom guard", () => {
  it("keeps Ctrl + wheel and pinches from zooming the page, and leaves plain scrolling alone", () => {
    const { unmount } = renderHook(() => usePageZoomGuard());
    const box = document.createElement("div");
    document.body.append(box);
    expect(fireEvent.wheel(box, { deltaY: -3, ctrlKey: true })).toBe(false);
    expect(fireEvent.wheel(box, { deltaY: 40 })).toBe(true);
    unmount();
    expect(fireEvent.wheel(box, { deltaY: -3, ctrlKey: true })).toBe(true);
    box.remove();
  });
});
