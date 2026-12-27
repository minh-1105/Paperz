import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ResizeHandle } from "./ResizeHandle";

function setup(value = 50, children?: React.ReactNode) {
  const onChange = vi.fn();
  render(
    <ResizeHandle
      label="Resize"
      value={value}
      min={20}
      max={80}
      step={5}
      toValue={(x) => x / 2}
      onChange={onChange}
    >
      {children}
    </ResizeHandle>,
  );
  return { onChange, handle: screen.getByRole("separator", { name: "Resize" }) };
}

describe("ResizeHandle", () => {
  it("pointer drag reports toValue of each move", () => {
    const { onChange, handle } = setup();
    fireEvent.pointerDown(handle, { clientX: 100, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 150, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 180, pointerId: 1 });
    fireEvent.pointerUp(handle, { clientX: 180, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 300, pointerId: 1 });
    expect(onChange.mock.calls).toEqual([[75], [90]]);
  });

  it("arrow keys step the value", () => {
    const { onChange, handle } = setup(50);
    fireEvent.keyDown(handle, { key: "ArrowRight" });
    fireEvent.keyDown(handle, { key: "ArrowLeft" });
    expect(onChange.mock.calls).toEqual([[55], [45]]);
  });

  it("a press on a child button does not drag", () => {
    const { onChange } = setup(50, <button type="button">swap</button>);
    const button = screen.getByRole("button", { name: "swap" });
    fireEvent.pointerDown(button, { clientX: 100, pointerId: 1 });
    fireEvent.pointerMove(button, { clientX: 150, pointerId: 1 });
    expect(onChange).not.toHaveBeenCalled();
  });

  it("exposes separator semantics", () => {
    const { handle } = setup(42);
    expect(handle.getAttribute("aria-orientation")).toBe("vertical");
    expect(handle.getAttribute("aria-valuenow")).toBe("42");
    expect(handle.getAttribute("aria-valuemin")).toBe("20");
    expect(handle.getAttribute("aria-valuemax")).toBe("80");
    expect(handle.tabIndex).toBe(0);
  });

  it("a horizontal handle moves with the pointer's y and ↑ / ↓", () => {
    const onChange = vi.fn();
    render(
      <ResizeHandle
        label="Split"
        orientation="horizontal"
        value={50}
        min={20}
        max={80}
        step={5}
        toValue={(y) => y / 2}
        onChange={onChange}
      />,
    );
    const handle = screen.getByRole("separator", { name: "Split" });
    expect(handle.getAttribute("aria-orientation")).toBe("horizontal");
    fireEvent.keyDown(handle, { key: "ArrowDown" });
    fireEvent.keyDown(handle, { key: "ArrowUp" });
    fireEvent.keyDown(handle, { key: "ArrowLeft" });
    fireEvent.keyDown(handle, { key: "ArrowRight" });
    expect(onChange.mock.calls).toEqual([[55], [45]]);
    onChange.mockClear();
    fireEvent.pointerDown(handle, { clientX: 7, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 7, clientY: 120, pointerId: 1 });
    expect(onChange.mock.calls).toEqual([[60]]);
  });
});
