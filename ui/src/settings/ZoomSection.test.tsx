import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";

const setZoom = vi.fn(() => Promise.resolve());
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ setZoom }) }));

import { setUiZoom } from "../shell/uiZoom";
import { ZoomSection } from "./ZoomSection";

describe("ZoomSection", () => {
  beforeEach(() => {
    localStorage.clear();
    act(() => setUiZoom(1));
    setZoom.mockClear();
  });

  it("shows the interface's zoom and changes it at once", () => {
    render(<ZoomSection />);
    const select = screen.getByRole("combobox", { name: "Cỡ giao diện" }) as HTMLSelectElement;
    expect(select.value).toBe("1");
    expect([...select.options].map((o) => o.textContent)).toEqual(["80%", "90%", "100%", "110%", "125%"]);
    fireEvent.change(select, { target: { value: "1.25" } });
    expect(setZoom).toHaveBeenCalledWith(1.25);
    expect(localStorage.getItem("paperz.uiZoom")).toBe("1.25");
    expect(select.value).toBe("1.25");
  });

  it("follows the keys", () => {
    render(<ZoomSection />);
    act(() => setUiZoom(0.9));
    expect((screen.getByRole("combobox", { name: "Cỡ giao diện" }) as HTMLSelectElement).value).toBe("0.9");
  });
});
