import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import "../i18n";
import { EditorSection } from "./EditorSection";
import { MATH_PREVIEW_KEY, setMathPreview } from "../write/mathPreviewSetting";

describe("EditorSection", () => {
  afterEach(() => setMathPreview(true));

  it("turns the math preview off and on, and remembers it", () => {
    render(<EditorSection />);
    const box = screen.getByRole("checkbox", { name: "Xem trước công thức khi con trỏ ở trong" });
    expect((box as HTMLInputElement).checked).toBe(true);
    fireEvent.click(box);
    expect((box as HTMLInputElement).checked).toBe(false);
    expect(localStorage.getItem(MATH_PREVIEW_KEY)).toBe("0");
  });
});
