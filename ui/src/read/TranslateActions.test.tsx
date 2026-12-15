import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import { TranslateActions, savedMode } from "./TranslateActions";

beforeEach(() => localStorage.clear());

describe("TranslateActions", () => {
  it("translates on click, and cannot while busy or without a section", () => {
    const onTranslate = vi.fn();
    const { rerender } = render(
      <TranslateActions mode="draft" onMode={() => {}} onTranslate={onTranslate} busy={false} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Dịch mục này" }));
    expect(onTranslate).toHaveBeenCalledTimes(1);
    rerender(<TranslateActions mode="draft" onMode={() => {}} onTranslate={onTranslate} busy />);
    expect((screen.getByRole("button", { name: "Dịch mục này" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
    rerender(
      <TranslateActions
        mode="draft"
        onMode={() => {}}
        onTranslate={onTranslate}
        busy={false}
        disabled
      />,
    );
    expect((screen.getByRole("button", { name: "Dịch mục này" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it("changes the mode and remembers it", () => {
    const onMode = vi.fn();
    render(<TranslateActions mode="draft" onMode={onMode} onTranslate={() => {}} busy={false} />);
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
});
