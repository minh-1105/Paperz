import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { LayoutMenu } from "./LayoutMenu";

function setup(onSwap?: () => void, narrow = false) {
  const props = {
    narrow,
    layout: "both" as const,
    onLayout: vi.fn(),
    panelOpen: true,
    onTogglePanel: vi.fn(),
    paneNames: ["Bản gốc", "Bản dịch"] as [string, string],
    onSwap,
    onClose: vi.fn(),
  };
  render(<LayoutMenu {...props} />);
  return props;
}

describe("LayoutMenu", () => {
  it("names the choices after the panes and marks the current one", () => {
    setup();
    const both = screen.getByRole("menuitemradio", { name: "Bản gốc & Bản dịch" });
    expect(both.getAttribute("aria-checked")).toBe("true");
    expect(
      screen.getByRole("menuitemradio", { name: "Chỉ bản gốc" }).getAttribute("aria-checked"),
    ).toBe("false");
    expect(screen.getByRole("menuitemradio", { name: "Chỉ bản dịch" })).toBeTruthy();
    expect(
      screen.getByRole("menuitemcheckbox", { name: "Bảng bên" }).getAttribute("aria-checked"),
    ).toBe("true");
  });

  it("chooses a layout and closes", () => {
    const p = setup();
    fireEvent.click(screen.getByRole("menuitemradio", { name: "Chỉ bản dịch" }));
    expect(p.onLayout).toHaveBeenCalledWith("right");
    expect(p.onClose).toHaveBeenCalled();
  });

  it("offers the swap only when there is one", () => {
    setup();
    expect(screen.queryByRole("menuitem", { name: "Đổi bên gốc / dịch" })).toBeNull();
  });

  it("swaps and closes", () => {
    const onSwap = vi.fn();
    const p = setup(onSwap);
    fireEvent.click(screen.getByRole("menuitem", { name: "Đổi bên gốc / dịch" }));
    expect(onSwap).toHaveBeenCalled();
    expect(p.onClose).toHaveBeenCalled();
  });

  it("closes on a press outside and on Escape", () => {
    const p = setup();
    fireEvent.pointerDown(document.body);
    expect(p.onClose).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(document, { key: "Escape" });
    expect(p.onClose).toHaveBeenCalledTimes(2);
  });

  it("keeps an acronym's capitals in the Only items", () => {
    render(
      <LayoutMenu
        layout="both"
        onLayout={() => {}}
        panelOpen
        onTogglePanel={() => {}}
        paneNames={["Trình soạn", "PDF"]}
        onClose={() => {}}
      />,
    );
    expect(screen.getByRole("menuitemradio", { name: "Chỉ PDF" })).toBeTruthy();
    expect(screen.getByRole("menuitemradio", { name: "Chỉ trình soạn" })).toBeTruthy();
  });

  it("cannot show both panes when the window is narrow", () => {
    const p = setup(undefined, true);
    const both = screen.getByRole("menuitemradio", { name: "Bản gốc & Bản dịch" }) as HTMLButtonElement;
    expect(both.disabled).toBe(true);
    expect(both.title).toBe("Cửa sổ hẹp quá để hiện hai bên cùng lúc");
    fireEvent.click(screen.getByRole("menuitemradio", { name: "Chỉ bản gốc" }));
    expect(p.onLayout).toHaveBeenCalledWith("left");
  });
});
