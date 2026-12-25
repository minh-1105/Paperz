import { describe, expect, it } from "vitest";
import { isMac, quickOpenKey } from "./keys";

describe("shortcut names", () => {
  it("tells a Mac from the user agent", () => {
    expect(isMac("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) AppleWebKit/605.1.15")).toBe(true);
    expect(isMac("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")).toBe(false);
  });

  it("names quick open's key as the platform writes it", () => {
    expect(quickOpenKey(true)).toBe("⌘P");
    expect(quickOpenKey(false)).toBe("Ctrl+P");
  });
});
