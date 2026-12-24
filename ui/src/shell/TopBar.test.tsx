import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { TopBar } from "./TopBar";

function setup() {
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

  it("toggles the side panel", () => {
    const p = setup();
    fireEvent.click(screen.getByRole("button", { name: "Ẩn/hiện bảng bên (Ctrl+B)" }));
    expect(p.onTogglePanel).toHaveBeenCalled();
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
