import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import "../i18n";
import { EditorSection } from "./EditorSection";
import { MATH_PREVIEW_KEY, setMathPreview } from "../write/mathPreviewSetting";
import { EDITOR_FONT_DEFAULT, EDITOR_FONT_KEY, setEditorFontSize } from "../write/editorFontSetting";

describe("EditorSection", () => {
  afterEach(() => {
    setMathPreview(true);
    setEditorFontSize(EDITOR_FONT_DEFAULT);
  });

  it("picks the editor's font size, and remembers it", () => {
    render(<EditorSection />);
    const select = screen.getByRole("combobox", { name: "Cỡ chữ mã nguồn" }) as HTMLSelectElement;
    expect(select.value).toBe("13.5");
    expect([...select.options].map((o) => o.textContent)).toContain("13.5 px (mặc định)");
    fireEvent.change(select, { target: { value: "16" } });
    expect(select.value).toBe("16");
    expect(localStorage.getItem(EDITOR_FONT_KEY)).toBe("16");
  });

  it("turns the math preview off and on, and remembers it", () => {
    render(<EditorSection />);
    const box = screen.getByRole("checkbox", { name: "Xem trước công thức khi con trỏ ở trong" });
    expect((box as HTMLInputElement).checked).toBe(true);
    fireEvent.click(box);
    expect((box as HTMLInputElement).checked).toBe(false);
    expect(localStorage.getItem(MATH_PREVIEW_KEY)).toBe("0");
  });
});
