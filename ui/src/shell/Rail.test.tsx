import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { Rail, railClick } from "./Rail";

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

const settings = { settingsOpen: false, onSettings: () => {} };

describe("Rail", () => {
  it("shows Library and Contents in read mode, the open one pressed", () => {
    const onPanel = vi.fn();
    render(<Rail mode="read" panel="contents" panelOpen onPanel={onPanel} {...settings} />);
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
    render(<Rail mode="read" panel="contents" panelOpen onPanel={vi.fn()} {...settings} />);
    const library = screen.getByRole("button", { name: "Thư viện" });
    expect(library.getAttribute("aria-keyshortcuts")).toBeNull();
  });

  it("shows Project files in write mode", () => {
    render(<Rail mode="write" panel="files" panelOpen={false} onPanel={vi.fn()} {...settings} />);
    expect(screen.getByRole("button", { name: "Thư viện" })).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Tệp của dự án" }).getAttribute("aria-pressed"),
    ).toBe("false");
    expect(screen.queryByRole("button", { name: "Mục lục" })).toBeNull();
  });

  it("has Settings at the bottom in both modes", () => {
    const onSettings = vi.fn();
    render(
      <Rail mode="write" panel="files" panelOpen onPanel={vi.fn()} settingsOpen onSettings={onSettings} />,
    );
    const button = screen.getByRole("button", { name: "Cài đặt" });
    expect(button.getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(button);
    expect(onSettings).toHaveBeenCalledTimes(1);
  });

  it("shows the set-aside count as a badge in read mode only", () => {
    const { rerender } = render(
      <Rail mode="read" panel="contents" panelOpen onPanel={() => {}} badges={{ setAside: 2 }} {...settings} />,
    );
    const button = screen.getByRole("button", { name: "Bản dịch bị gác lại (2)" });
    expect(button.querySelector(".badge")?.textContent).toBe("2");
    rerender(
      <Rail mode="read" panel="contents" panelOpen onPanel={() => {}} badges={{ setAside: 0 }} {...settings} />,
    );
    const plain = screen.getByRole("button", { name: "Bản dịch bị gác lại" });
    expect(plain.querySelector(".badge")).toBeNull();
    rerender(
      <Rail mode="write" panel="files" panelOpen onPanel={() => {}} badges={{ setAside: 2 }} {...settings} />,
    );
    expect(screen.queryByRole("button", { name: /gác lại/ })).toBeNull();
  });

  it("has Search and Glossary in both modes, Glossary with the pending count", () => {
    const { rerender } = render(
      <Rail mode="read" panel="contents" panelOpen onPanel={() => {}} badges={{ glossary: 3 }} {...settings} />,
    );
    expect(screen.getByRole("button", { name: "Tìm kiếm" })).toBeTruthy();
    const glossary = screen.getByRole("button", { name: "Thuật ngữ (3)" });
    expect(glossary.querySelector(".badge")?.textContent).toBe("3");
    rerender(
      <Rail mode="write" panel="files" panelOpen onPanel={() => {}} badges={{ glossary: 3 }} {...settings} />,
    );
    expect(screen.getByRole("button", { name: "Tìm kiếm" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Thuật ngữ (3)" })).toBeTruthy();
  });
});
