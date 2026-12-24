import { beforeEach, describe, expect, it } from "vitest";
import { THEME_KEY, applyTheme, loadTheme, setTheme } from "./theme";

describe("theme", () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
  });

  it("is black and white unless a known theme was chosen", () => {
    expect(loadTheme()).toBe("mono");
    localStorage.setItem(THEME_KEY, "solarized");
    expect(loadTheme()).toBe("mono");
    localStorage.setItem(THEME_KEY, "ivory");
    expect(loadTheme()).toBe("ivory");
  });

  it("is black and white when storage is blocked", () => {
    const blocked = {
      getItem: () => {
        throw new Error("blocked");
      },
    } as unknown as Storage;
    expect(loadTheme(blocked)).toBe("mono");
  });

  it("sets the theme on the page and remembers it", () => {
    setTheme("night");
    expect(document.documentElement.getAttribute("data-theme")).toBe("night");
    expect(localStorage.getItem(THEME_KEY)).toBe("night");
    setTheme("mono");
    expect(document.documentElement.hasAttribute("data-theme")).toBe(false);
    expect(localStorage.getItem(THEME_KEY)).toBe("mono");
  });

  it("applies to any root", () => {
    const root = document.createElement("div");
    applyTheme("ivory", root);
    expect(root.getAttribute("data-theme")).toBe("ivory");
  });
});
