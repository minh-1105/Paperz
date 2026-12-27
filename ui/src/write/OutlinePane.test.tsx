import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { OutlineItem } from "./outline";
import { OutlinePane } from "./OutlinePane";

const items: OutlineItem[] = [
  { level: 0, title: "Phần", line: 1, label: null },
  { level: 2, title: "Một", line: 3, label: null },
  { level: 2, title: "Hai", line: 9, label: null },
];

const heading = (name: string) => screen.queryByRole("button", { name });

describe("OutlinePane", () => {
  it("lists the headings indented by level and goes to one with its index", () => {
    const onGoto = vi.fn();
    render(<OutlinePane items={items} cursorLine={null} onGoto={onGoto} />);
    fireEvent.click(screen.getByRole("button", { name: "Hai" }));
    expect(onGoto).toHaveBeenCalledWith(9, 2);
    const level = (name: string) => heading(name)?.parentElement?.style.getPropertyValue("--level");
    expect([level("Phần"), level("Một")]).toEqual(["0", "2"]);
  });

  it("folds a heading that has headings under it", () => {
    render(<OutlinePane items={items} cursorLine={null} onGoto={() => {}} />);
    expect(heading("Gập Một")).toBeNull();
    const fold = screen.getByRole("button", { name: "Gập Phần" });
    expect(fold.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(fold);
    expect(heading("Một")).toBeNull();
    expect(heading("Hai")).toBeNull();
    const unfold = screen.getByRole("button", { name: "Mở rộng Phần" });
    expect(unfold.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(unfold);
    expect(heading("Một")).toBeTruthy();
  });

  it("marks the heading the cursor is under", () => {
    const { rerender } = render(<OutlinePane items={items} cursorLine={11} onGoto={() => {}} />);
    const current = () =>
      [...document.querySelectorAll('[aria-current="location"]')].map((el) => el.textContent);
    expect(current()).toEqual(["Hai"]);
    rerender(<OutlinePane items={items} cursorLine={3} onGoto={() => {}} />);
    expect(current()).toEqual(["Một"]);
    rerender(<OutlinePane items={items} cursorLine={null} onGoto={() => {}} />);
    expect(current()).toEqual([]);
  });

  it("keeps a heading folded when the lines above it change", () => {
    const { rerender } = render(<OutlinePane items={items} cursorLine={null} onGoto={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Gập Phần" }));
    const shifted = items.map((item) => ({ ...item, line: item.line + 3 }));
    rerender(<OutlinePane items={shifted} cursorLine={null} onGoto={() => {}} />);
    expect(screen.getByRole("button", { name: "Mở rộng Phần" })).toBeTruthy();
    expect(heading("Một")).toBeNull();
  });

  it("tells headings of the same level and title apart by their order", () => {
    const twice: OutlineItem[] = [
      { level: 2, title: "A", line: 1, label: null },
      { level: 3, title: "x", line: 2, label: null },
      { level: 2, title: "A", line: 3, label: null },
      { level: 3, title: "y", line: 4, label: null },
    ];
    render(<OutlinePane items={twice} cursorLine={null} onGoto={() => {}} />);
    fireEvent.click(screen.getAllByRole("button", { name: "Gập A" })[1] as HTMLElement);
    expect(heading("x")).toBeTruthy();
    expect(heading("y")).toBeNull();
  });

  it("marks the nearest shown heading when the current one is folded away", () => {
    render(<OutlinePane items={items} cursorLine={11} onGoto={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Gập Phần" }));
    expect(heading("Phần")?.getAttribute("aria-current")).toBe("location");
    fireEvent.click(screen.getByRole("button", { name: "Mở rộng Phần" }));
    expect(heading("Phần")?.getAttribute("aria-current")).toBeNull();
    expect(heading("Hai")?.getAttribute("aria-current")).toBe("location");
  });

  it("keeps two headings on one line apart", () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    const same: OutlineItem[] = [
      { level: 2, title: "A", line: 1, label: null },
      { level: 2, title: "B", line: 1, label: null },
    ];
    render(<OutlinePane items={same} cursorLine={1} onGoto={() => {}} />);
    expect(error).not.toHaveBeenCalled();
    error.mockRestore();
  });
});
