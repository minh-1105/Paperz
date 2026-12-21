import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { TranslateActions } from "./TranslateActions";

const base = {
  onTranslate: () => {},
  onRetranslate: () => {},
  onStop: () => {},
  running: false,
};

describe("TranslateActions", () => {
  it("translates on click, and cannot without a section", () => {
    const onTranslate = vi.fn();
    const { rerender } = render(
      <TranslateActions {...base} onTranslate={onTranslate} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Dịch mục này" }));
    expect(onTranslate).toHaveBeenCalledTimes(1);
        rerender(
      <TranslateActions {...base} onTranslate={onTranslate} disabled />,
    );
    expect((screen.getByRole("button", { name: "Dịch mục này" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it("becomes Stop while running", () => {
    const onStop = vi.fn();
    render(<TranslateActions {...base} running onStop={onStop} />);
    expect(screen.queryByRole("button", { name: "Dịch mục này" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Dừng" }));
    expect(onStop).toHaveBeenCalledTimes(1);
    expect(
      (screen.getByRole("button", { name: "Thêm cách dịch" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it("covers the whole paper, without the section's menu", () => {
    const onTranslate = vi.fn();
    render(
      <TranslateActions scope="paper" onTranslate={onTranslate} onStop={() => {}} running={false} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Dịch" }));
    expect(onTranslate).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Thêm cách dịch" })).toBeNull();
  });

  it("offers Translate again in its menu", () => {
    const onRetranslate = vi.fn();
    render(<TranslateActions {...base} onRetranslate={onRetranslate} />);
    fireEvent.click(screen.getByRole("button", { name: "Thêm cách dịch" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Dịch lại cả mục" }));
    expect(onRetranslate).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).toBeNull();
  });
});
