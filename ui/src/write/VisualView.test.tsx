import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { VisualView } from "./VisualView";

describe("VisualView", () => {
  it("shows headings, styled text, math and small commands; a click goes to the line", () => {
    const onLine = vi.fn();
    render(
      <VisualView
        text={"\\section{Intro}\nWe use \\emph{this} and $x$.\n\n\\includegraphics{a.png}"}
        label="main.tex"
        onLine={onLine}
      />,
    );
    expect(screen.getByRole("heading", { name: "Intro" })).toBeTruthy();
    expect(screen.getByText("this").tagName).toBe("EM");
    expect(document.querySelector(".katex")).not.toBeNull();
    expect(screen.getByText("\\includegraphics{a.png}").className).toBe("visual-command");
    fireEvent.click(screen.getByText("\\includegraphics{a.png}"));
    expect(onLine).toHaveBeenCalledWith(4);
  });
});
