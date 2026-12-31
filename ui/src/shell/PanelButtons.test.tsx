import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { PanelButtons, railClick } from "./PanelButtons";

describe("railClick", () => {
  it("closes the open active panel, opens anything else", () => {
    expect(railClick({ panel: "contents", panelOpen: true }, "contents")).toEqual({
      panel: "contents",
      panelOpen: false,
    });
    expect(railClick({ panel: "contents", panelOpen: false }, "contents")).toEqual({
      panel: "contents",
      panelOpen: true,
    });
    expect(railClick({ panel: "contents", panelOpen: true }, "library")).toEqual({
      panel: "library",
      panelOpen: true,
    });
  });
});

const settings = { narrow: false };

describe("PanelButtons", () => {
  it("shows Library and Contents in read mode, the open one pressed", () => {
    const onPanel = vi.fn();
    render(<PanelButtons mode="read" panel="contents" panelOpen onPanel={onPanel} {...settings} />);
    expect(screen.getByRole("button", { name: "Thư viện" }).getAttribute("aria-pressed")).toBe(
      "false",
    );
    const contents = screen.getByRole("button", { name: "Mục lục" });
    expect(contents.getAttribute("aria-pressed")).toBe("true");
    expect(screen.queryByRole("button", { name: "Tệp của dự án" })).toBeNull();
    fireEvent.click(contents);
    expect(onPanel).toHaveBeenCalledWith("contents");
  });

  it("keeps the Library button's name, without claiming quick open's key as its own", () => {
    render(<PanelButtons mode="read" panel="contents" panelOpen onPanel={vi.fn()} {...settings} />);
    const library = screen.getByRole("button", { name: "Thư viện" });
    expect(library.getAttribute("aria-keyshortcuts")).toBeNull();
  });

  it("shows Project files in write mode", () => {
    render(<PanelButtons mode="write" panel="files" panelOpen={false} onPanel={vi.fn()} {...settings} />);
    expect(screen.getByRole("button", { name: "Thư viện" })).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Tệp của dự án" }).getAttribute("aria-pressed"),
    ).toBe("false");
    expect(screen.queryByRole("button", { name: "Mục lục" })).toBeNull();
  });

  it("shows the set-aside count as a badge in read mode only", () => {
    const { rerender } = render(
      <PanelButtons mode="read" panel="contents" panelOpen onPanel={() => {}} badges={{ setAside: 2 }} {...settings} />,
    );
    const button = screen.getByRole("button", { name: "Bản dịch bị gác lại (2)" });
    expect(button.querySelector(".badge")?.textContent).toBe("2");
    rerender(
      <PanelButtons mode="read" panel="contents" panelOpen onPanel={() => {}} badges={{ setAside: 0 }} {...settings} />,
    );
    const plain = screen.getByRole("button", { name: "Bản dịch bị gác lại" });
    expect(plain.querySelector(".badge")).toBeNull();
    rerender(
      <PanelButtons mode="write" panel="files" panelOpen onPanel={() => {}} badges={{ setAside: 2 }} {...settings} />,
    );
    expect(screen.queryByRole("button", { name: /gác lại/ })).toBeNull();
  });

  it("has Search and Glossary in both modes, Glossary with the pending count", () => {
    const { rerender } = render(
      <PanelButtons mode="read" panel="contents" panelOpen onPanel={() => {}} badges={{ glossary: 3 }} {...settings} />,
    );
    expect(screen.getByRole("button", { name: "Tìm kiếm" })).toBeTruthy();
    const glossary = screen.getByRole("button", { name: "Thuật ngữ (3)" });
    expect(glossary.querySelector(".badge")?.textContent).toBe("3");
    rerender(
      <PanelButtons mode="write" panel="files" panelOpen onPanel={() => {}} badges={{ glossary: 3 }} {...settings} />,
    );
    expect(screen.getByRole("button", { name: "Tìm kiếm" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Thuật ngữ (3)" })).toBeTruthy();
  });

  it("names the shortcut in the Files and Search tooltips", () => {
    const { rerender } = render(<PanelButtons mode="write" panel="files" panelOpen={false} onPanel={vi.fn()} {...settings} />);
    act(() => screen.getByRole("button", { name: "Tệp của dự án" }).focus());
    expect(screen.getByRole("tooltip").textContent).toContain("Ctrl+Shift+E");
    act(() => screen.getByRole("button", { name: "Tìm kiếm" }).focus());
    expect(screen.getByRole("tooltip").textContent).toContain("Ctrl+Shift+F");
    rerender(<PanelButtons mode="read" panel="contents" panelOpen={false} onPanel={vi.fn()} {...settings} />);
    act(() => screen.getByRole("button", { name: "Mục lục" }).focus());
    expect(screen.getByRole("tooltip").textContent).toContain("Ctrl+Shift+E");
  });

  it("keeps focus where it was when a button is pressed", () => {
    render(
      <>
        <input aria-label="text" />
        <PanelButtons mode="write" panel="files" panelOpen={false} onPanel={vi.fn()} {...settings} />
      </>,
    );
    const input = screen.getByRole("textbox", { name: "text" });
    input.focus();
    const notPrevented = fireEvent.mouseDown(screen.getByRole("button", { name: "Tìm kiếm" }));
    expect(notPrevented).toBe(false);
    expect(document.activeElement).toBe(input);
  });
});

describe("PanelButtons in a narrow window", () => {
  it("collapses into one Panels menu", () => {
    const onPanel = vi.fn();
    render(<PanelButtons mode="read" panel="contents" panelOpen onPanel={onPanel} narrow />);
    expect(screen.queryByRole("button", { name: "Thư viện" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Bảng" }));
    const menu = screen.getByRole("menu");
    expect(within(menu).getByRole("menuitemradio", { name: "Thư viện" })).toBeTruthy();
    expect(
      within(menu).getByRole("menuitemradio", { name: "Mục lục" }).getAttribute("aria-checked"),
    ).toBe("true");
    fireEvent.click(within(menu).getByRole("menuitemradio", { name: "Tìm kiếm" }));
    expect(onPanel).toHaveBeenCalledWith("search");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("closes the menu on Escape without choosing", () => {
    const onPanel = vi.fn();
    render(<PanelButtons mode="read" panel="contents" panelOpen onPanel={onPanel} narrow />);
    fireEvent.click(screen.getByRole("button", { name: "Bảng" }));
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(onPanel).not.toHaveBeenCalled();
  });

  it("marks the button when a panel has a count", () => {
    const { rerender } = render(
      <PanelButtons mode="read" panel="contents" panelOpen={false} onPanel={vi.fn()} badges={{ glossary: 3 }} narrow />,
    );
    const button = screen.getByRole("button", { name: "Bảng, có số đếm" });
    expect(button.querySelector(".dot")).toBeTruthy();
    fireEvent.click(button);
    expect(screen.getByRole("menuitemradio", { name: "Thuật ngữ (3)" })).toBeTruthy();
    rerender(
      <PanelButtons mode="read" panel="contents" panelOpen={false} onPanel={vi.fn()} badges={{ glossary: 0 }} narrow />,
    );
    expect(screen.getByRole("button", { name: "Bảng" }).querySelector(".dot")).toBeNull();
  });
});
