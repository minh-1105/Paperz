import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import "../i18n";
import { FileChip } from "./FileChip";

describe("FileChip", () => {
  it("names the open file by its last part, the whole path in its title", () => {
    render(<FileChip path="chapters/intro.tex" dirty={false} />);
    const chip = screen.getByText("intro.tex");
    expect(chip.closest("[title]")?.getAttribute("title")).toBe("chapters/intro.tex");
    expect(screen.queryByRole("img", { name: "chưa lưu" })).toBeNull();
  });

  it("marks unsaved edits", () => {
    render(<FileChip path="main.tex" dirty />);
    expect(screen.getByRole("img", { name: "chưa lưu" })).toBeTruthy();
  });

  it("shows nothing with no file open", () => {
    const { container } = render(<FileChip path={null} dirty={false} />);
    expect(container.textContent).toBe("");
  });
});
