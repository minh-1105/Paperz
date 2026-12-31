import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { TopBar } from "./TopBar";

function setup(extra: { settingsOpen?: boolean } = {}) {
  const props = {
    title: "Attention Is All You Need",
    mode: "read" as const,
    onMode: vi.fn(),
    panelOpen: true,
    onTogglePanel: vi.fn(),
    layout: "both" as const,
    onLayout: vi.fn(),
    paneNames: ["Bản gốc", "Bản dịch"] as [string, string],
    windowActions: { close: vi.fn(), minimize: vi.fn(), toggleMaximize: vi.fn() },
    panel: "contents" as const,
    onPanel: vi.fn(),
    settingsOpen: extra.settingsOpen ?? false,
    onSettings: vi.fn(),
  };
  render(<TopBar {...props} />);
  return props;
}

describe("TopBar", () => {
  it("switches mode", () => {
    const p = setup();
    expect(screen.getByRole("radio", { name: "Đọc & dịch" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    fireEvent.click(screen.getByRole("radio", { name: "Viết LaTeX" }));
    expect(p.onMode).toHaveBeenCalledWith("write");
  });

  it("names the mode options when a narrow window hides their labels", () => {
    setup();
    for (const name of ["Đọc & dịch", "Viết LaTeX"]) {
      const option = screen.getByRole("radio", { name });
      // The visible label is hidden by CSS in a narrow window: the name must not rest on it.
      expect(option.getAttribute("aria-label")).toBe(name);
      expect(option.querySelector(`[title="${name}"]`)).not.toBeNull();
    }
  });

  it("shows the panel buttons after the brand, and Settings before the window buttons", () => {
    const p = setup();
    const before = (a: Element, b: Element) =>
      Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    const library = screen.getByRole("button", { name: "Thư viện" });
    expect(before(library, screen.getByRole("radio", { name: "Đọc & dịch" }))).toBe(true);
    const settings = screen.getByRole("button", { name: "Cài đặt" });
    expect(before(screen.getByRole("button", { name: "Bố cục" }), settings)).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Mục lục" }));
    expect(p.onPanel).toHaveBeenCalledWith("contents");
    fireEvent.click(settings);
    expect(p.onSettings).toHaveBeenCalledTimes(1);
    expect(settings.getAttribute("aria-pressed")).toBe("false");
  });

  it("shows Settings pressed while it is open", () => {
    setup({ settingsOpen: true });
    expect(screen.getByRole("button", { name: "Cài đặt" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("has no side-panel toggle button", () => {
    setup();
    expect(screen.queryByRole("button", { name: /Ẩn\/hiện bảng bên/ })).toBeNull();
  });

  it("no panel button is a drag region", () => {
    setup();
    for (const name of ["Thư viện", "Mục lục", "Tìm kiếm", "Cài đặt"]) {
      expect(screen.getByRole("button", { name }).hasAttribute("data-tauri-drag-region")).toBe(false);
    }
  });

  it("opens the layout menu", () => {
    setup();
    const button = screen.getByRole("button", { name: "Bố cục" });
    expect(button.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(button);
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("menu")).toBeTruthy();
  });

  it("shows the title", () => {
    setup();
    expect(screen.getByText("Attention Is All You Need")).toBeTruthy();
  });
});
