import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import "../i18n";
import { setTheme } from "../shell/theme";
import { ThemeSection } from "./ThemeSection";

describe("ThemeSection", () => {
  beforeEach(() => {
    localStorage.clear();
    act(() => setTheme("mono"));
  });

  it("offers the three themes and changes the app's at once", () => {
    render(<ThemeSection />);
    const select = screen.getByRole("combobox", { name: "Màu giao diện" }) as HTMLSelectElement;
    expect([...select.options].map((o) => o.textContent)).toEqual(["Đen trắng", "Giấy ngà", "Đêm"]);
    expect(select.value).toBe("mono");
    fireEvent.change(select, { target: { value: "night" } });
    expect(document.documentElement.getAttribute("data-theme")).toBe("night");
    expect(localStorage.getItem("paperz.theme")).toBe("night");
    expect(select.value).toBe("night");
  });
});
