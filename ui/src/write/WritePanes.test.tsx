import { fireEvent, render, screen } from "@testing-library/react";
import { useContext } from "react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { ToolbarHostContext } from "./toolbarHost";
import { WritePanes } from "./WritePanes";

describe("WritePanes", () => {
  it("shows the SyncTeX arrows only when it can jump", () => {
    const { rerender } = render(
      <WritePanes layout="both" split={50} onSplit={() => {}} left="L" right="R" />,
    );
    expect(screen.queryByRole("button", { name: "Đến chỗ này trong PDF" })).toBeNull();
    const toPdf = vi.fn();
    const toSource = vi.fn();
    rerender(
      <WritePanes
        layout="both"
        split={50}
        onSplit={() => {}}
        left="L"
        right="R"
        sync={{ toPdf, toSource }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Đến chỗ này trong PDF" }));
    fireEvent.click(screen.getByRole("button", { name: /Đến mã nguồn/ }));
    expect(toPdf).toHaveBeenCalledTimes(1);
    expect(toSource).toHaveBeenCalledTimes(1);
  });

  it("puts a toolbar slot across both panes and hands it to the right one", () => {
    function Probe() {
      const host = useContext(ToolbarHostContext);
      return (
        <span data-testid="probe">
          {String(host?.el.className)}
          {host?.lead}
        </span>
      );
    }
    const { container, rerender } = render(
      <WritePanes layout="both" split={50} onSplit={() => {}} left="L" right={<Probe />} lead="main.tex" />,
    );
    expect(screen.getByTestId("probe").textContent).toBe("pane-toolbarmain.tex");
    // A row of its own over the editor, the divider and the PDF, not inside the editor's pane.
    expect(container.querySelector(".write-panes.hosted > .pane-toolbar")).toBeTruthy();
    expect(container.querySelector(".pane > .pane-toolbar")).toBeNull();
    rerender(<WritePanes layout="right" split={50} onSplit={() => {}} left="L" right={<Probe />} />);
    expect(screen.getByTestId("probe").textContent).toBe("undefined");
    expect(container.querySelector(".pane-toolbar")).toBeNull();
    expect(container.querySelector(".write-panes.hosted")).toBeNull();
    // Only the editor: the PDF pane's notices and log would be hidden, so its toolbar stays there.
    rerender(<WritePanes layout="left" split={50} onSplit={() => {}} left="L" right={<Probe />} />);
    expect(screen.getByTestId("probe").textContent).toBe("undefined");
    expect(container.querySelector(".pane-toolbar")).toBeNull();
  });

  it("keeps the editor pane at 280 px or more", () => {
    const { container } = render(
      <WritePanes layout="both" split={20} onSplit={() => {}} left="L" right="R" />,
    );
    const grid = (container.querySelector(".write-panes") as HTMLElement).style.gridTemplateColumns;
    expect(grid).toContain("max(280px");
  });
});
