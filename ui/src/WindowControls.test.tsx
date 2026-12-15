import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "./i18n";
import { WindowControls } from "./WindowControls";

describe("WindowControls", () => {
  it("closes, minimizes and zooms the window", () => {
    const actions = { close: vi.fn(), minimize: vi.fn(), toggleMaximize: vi.fn() };
    render(<WindowControls actions={actions} />);
    fireEvent.click(screen.getByLabelText("Đóng"));
    fireEvent.click(screen.getByLabelText("Thu nhỏ"));
    fireEvent.click(screen.getByLabelText("Phóng to"));
    expect(actions.close).toHaveBeenCalledOnce();
    expect(actions.minimize).toHaveBeenCalledOnce();
    expect(actions.toggleMaximize).toHaveBeenCalledOnce();
  });
});
