import { afterEach, describe, expect, it, vi } from "vitest";
import {
  EDITOR_FONT_DEFAULT,
  EDITOR_FONT_KEY,
  EDITOR_FONT_SIZES,
  loadEditorFontSize,
  setEditorFontSize,
  subscribeEditorFontSize,
} from "./editorFontSetting";

function storage(value: string | null): Storage {
  const s = new Map<string, string>();
  if (value !== null) s.set(EDITOR_FONT_KEY, value);
  return {
    getItem: (k: string) => s.get(k) ?? null,
    setItem: (k: string, v: string) => void s.set(k, v),
  } as unknown as Storage;
}

describe("editor font size", () => {
  afterEach(() => setEditorFontSize(EDITOR_FONT_DEFAULT));

  it("is today's size by default, and the default is one of the steps", () => {
    expect(EDITOR_FONT_DEFAULT).toBe(13.5);
    expect(EDITOR_FONT_SIZES).toContain(EDITOR_FONT_DEFAULT);
    expect(loadEditorFontSize(storage(null))).toBe(13.5);
  });

  it("reads a remembered step, and falls back on anything else", () => {
    expect(loadEditorFontSize(storage("16"))).toBe(16);
    expect(loadEditorFontSize(storage("17"))).toBe(13.5);
    expect(loadEditorFontSize(storage("big"))).toBe(13.5);
    const blocked = { getItem: () => { throw new Error("blocked"); } } as unknown as Storage;
    expect(loadEditorFontSize(blocked)).toBe(13.5);
  });

  it("remembers a new size and tells the listeners", () => {
    const s = storage(null);
    const listener = vi.fn();
    const stop = subscribeEditorFontSize(listener);
    setEditorFontSize(18, s);
    expect(s.getItem(EDITOR_FONT_KEY)).toBe("18");
    expect(listener).toHaveBeenCalledTimes(1);
    stop();
  });
});
