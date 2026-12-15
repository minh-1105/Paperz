import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import { TranslateActions, savedMode } from "./TranslateActions";

beforeEach(() => localStorage.clear());

const base = {
  mode: "draft" as const,
  onMode: () => {},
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

  it("changes the mode and remembers it", () => {
    const onMode = vi.fn();
    render(<TranslateActions {...base} onMode={onMode} />);
    fireEvent.change(screen.getByRole("combobox", { name: "Chế độ dịch" }), {
      target: { value: "careful" },
    });
    expect(onMode).toHaveBeenCalledWith("careful");
    expect(savedMode()).toBe("careful");
  });

  it("reads draft when nothing or nonsense is stored", () => {
    expect(savedMode()).toBe("draft");
    localStorage.setItem("paperz.translateMode", "fast");
    expect(savedMode()).toBe("draft");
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

  it("offers Translate again in its menu", () => {
    const onRetranslate = vi.fn();
    render(<TranslateActions {...base} onRetranslate={onRetranslate} />);
    fireEvent.click(screen.getByRole("button", { name: "Thêm cách dịch" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Dịch lại cả mục" }));
    expect(onRetranslate).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).toBeNull();
  });
});
