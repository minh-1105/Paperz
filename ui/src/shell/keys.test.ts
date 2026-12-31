import { describe, expect, it } from "vitest";
import { isMac, panelKey, quickOpenKey } from "./keys";

describe("shortcut names", () => {
  it("tells a Mac from the user agent", () => {
    expect(isMac("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) AppleWebKit/605.1.15")).toBe(true);
    expect(isMac("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")).toBe(false);
  });

  it("names quick open's key as the platform writes it", () => {
    expect(quickOpenKey(true)).toBe("⌘P");
    expect(quickOpenKey(false)).toBe("Ctrl+P");
  });

  it("names the panel shortcuts as the platform writes them", () => {
    expect(panelKey("files", false)).toBe("Ctrl+Shift+E");
    expect(panelKey("search", false)).toBe("Ctrl+Shift+F");
    expect(panelKey("files", true)).toBe("⇧⌘E");
    expect(panelKey("search", true)).toBe("⇧⌘F");
  });
});
