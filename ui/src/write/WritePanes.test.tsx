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

  it("puts a toolbar slot over the left pane and hands it to the right one", () => {
    function Probe() {
      const host = useContext(ToolbarHostContext);
      return <span data-testid="probe">{String(host?.className)}</span>;
    }
    const { container, rerender } = render(
      <WritePanes layout="both" split={50} onSplit={() => {}} left="L" right={<Probe />} />,
    );
    expect(screen.getByTestId("probe").textContent).toBe("pane-toolbar");
    expect(container.querySelector(".pane:first-child > .pane-toolbar")).toBeTruthy();
    rerender(<WritePanes layout="right" split={50} onSplit={() => {}} left="L" right={<Probe />} />);
    expect(screen.getByTestId("probe").textContent).toBe("undefined");
    expect(container.querySelector(".pane-toolbar")).toBeNull();
  });
});
