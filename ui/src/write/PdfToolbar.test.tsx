import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { PdfToolbar, type ToolButton } from "./PdfToolbar";
import { ToolbarHostContext } from "./toolbarHost";

const open = (over: Partial<ToolButton> = {}): ToolButton => ({
  id: "open",
  icon: "openProject",
  label: "Mở project",
  onClick: () => {},
  fold: 4,
  ...over,
});
const link = (over: Partial<ToolButton> = {}): ToolButton => ({
  id: "link",
  icon: "link",
  label: "Liên kết",
  onClick: () => {},
  pressed: false,
  ...over,
});

describe("PdfToolbar", () => {
  it("names every button by its label, shown in its tooltip", () => {
    render(<PdfToolbar label="PDF" buttons={[link()]} />);
    const button = screen.getByRole("button", { name: "Liên kết" });
    act(() => button.focus());
    expect(screen.getByRole("tooltip").textContent).toContain("Liên kết");
  });

  it("shows a toggle's state as pressed", () => {
    render(<PdfToolbar label="PDF" buttons={[link({ pressed: true })]} />);
    expect(screen.getByRole("button", { name: "Liên kết" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("gives a foldable button a row in the more menu, which runs it and closes", () => {
    const onClick = vi.fn();
    render(<PdfToolbar label="PDF" buttons={[open({ onClick })]} />);
    expect(screen.getByRole("button", { name: "Mở project" }).closest("[data-fold]")?.getAttribute("data-fold")).toBe("4");
    fireEvent.click(screen.getByRole("button", { name: "Thêm" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Mở project" }));
    expect(onClick).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("gives a folded toggle a checkbox row", () => {
    render(<PdfToolbar label="PDF" buttons={[link({ pressed: true, fold: 5 })]} />);
    fireEvent.click(screen.getByRole("button", { name: "Thêm" }));
    expect(screen.getByRole("menuitemcheckbox", { name: "Liên kết" }).getAttribute("aria-checked")).toBe("true");
  });

  it("closes the menu on Escape and gives the focus back to its button", () => {
    render(<PdfToolbar label="PDF" buttons={[open()]} />);
    const more = screen.getByRole("button", { name: "Thêm" });
    fireEvent.click(more);
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(more);
  });

  it("has no more button when nothing can fold", () => {
    render(<PdfToolbar label="PDF" start={<button type="button">Biên dịch</button>} buttons={[link()]} />);
    expect(screen.queryByRole("button", { name: "Thêm" })).toBeNull();
  });

  it("announces the status, shown as a mark", () => {
    render(<PdfToolbar label="PDF" buttons={[]} status={{ kind: "ok", text: "Xong trong 2.0 s" }} />);
    expect(screen.getByRole("status").textContent).toBe("Xong trong 2.0 s");
    fireEvent.click(screen.getByRole("button", { name: "Thêm" }));
    expect(screen.getByRole("menu").textContent).toContain("Xong trong 2.0 s");
  });

  it("never folds start and end", () => {
    render(
      <PdfToolbar
        label="PDF"
        start={<button type="button">Biên dịch</button>}
        buttons={[open()]}
        end={<button type="button">Lưu</button>}
      />,
    );
    for (const name of ["Biên dịch", "Lưu"]) {
      expect(screen.getByRole("button", { name }).closest("[data-fold]")).toBeNull();
    }
  });

  it("puts a foldable control that is not a button in the menu too", () => {
    render(
      <PdfToolbar
        label="PDF"
        buttons={[]}
        extras={[{ id: "engine", fold: 2, node: <select aria-label="Engine" /> }]}
      />,
    );
    expect(screen.getAllByRole("combobox", { name: "Engine" })).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Thêm" }));
    expect(screen.getAllByRole("combobox", { name: "Engine" })).toHaveLength(2);
  });

  it("puts the tail and the controls marked end after the spacer, in that order", () => {
    render(
      <PdfToolbar
        label="PDF"
        start={<button type="button">Start</button>}
        buttons={[open(), link({ end: true })]}
        extras={[{ id: "zoom", fold: 6, end: true, node: <button type="button">Zoom</button> }]}
        tail={<button type="button">Tail</button>}
      />,
    );
    const bar = screen.getByRole("toolbar", { name: "PDF" });
    const order = [...bar.children].map((el) =>
      el.classList.contains("spacer")
        ? "|"
        : el.textContent || (el.getAttribute("aria-label") ?? el.querySelector("button")?.getAttribute("aria-label")),
    );
    expect(order.slice(0, 6)).toEqual(["Start", "Mở project", "|", "Tail", "Liên kết", "Zoom"]);
  });
});

describe("PdfToolbar in a toolbar host", () => {
  function Hosted() {
    const [host, setHost] = useState<HTMLDivElement | null>(null);
    return (
      <>
        <div data-testid="host" ref={setHost} />
        <div data-testid="pane">
          <ToolbarHostContext.Provider value={host ? { el: host, lead: <span>main.tex</span> } : null}>
            <PdfToolbar label="PDF" buttons={[link(), open()]} />
          </ToolbarHostContext.Provider>
        </div>
      </>
    );
  }

  it("renders into the host when there is one, its more menu too", () => {
    render(<Hosted />);
    const host = screen.getByTestId("host");
    const bar = within(host).getByRole("toolbar", { name: "PDF" });
    expect(within(screen.getByTestId("pane")).queryByRole("toolbar")).toBeNull();
    fireEvent.click(within(bar).getByRole("button", { name: "Thêm" }));
    expect(within(host).getByRole("menu")).toBeTruthy();
  });

  it("starts with the host's lead (the open file)", () => {
    render(<Hosted />);
    const bar = within(screen.getByTestId("host")).getByRole("toolbar", { name: "PDF" });
    expect(bar.firstElementChild?.textContent).toBe("main.tex");
  });
});
