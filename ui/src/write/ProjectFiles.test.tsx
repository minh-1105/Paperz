import { fireEvent, render, screen, within } from "@testing-library/react";
import type { ComponentProps } from "react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { FileEntry } from "../api/generated";
import { ProjectFiles } from "./ProjectFiles";

const tree: FileEntry[] = [
  { path: "sections", kind: "dir", size: 0 },
  { path: "sections/intro.tex", kind: "file", size: 10 },
  { path: "main.tex", kind: "file", size: 20 },
];

function props(over: Partial<ComponentProps<typeof ProjectFiles>> = {}): ComponentProps<typeof ProjectFiles> {
  return {
    tree: { status: "done", value: tree },
    open: [],
    onToggle: vi.fn(),
    file: "main.tex",
    dirty: false,
    onOpen: vi.fn(),
    onNewFile: vi.fn(() => Promise.resolve()),
    onNewDir: vi.fn(() => Promise.resolve()),
    onUpload: vi.fn(() => Promise.resolve()),
    onRename: vi.fn(() => Promise.resolve()),
    onDelete: vi.fn(() => Promise.resolve()),
    outline: [],
    onGoto: vi.fn(),
    ...over,
  };
}

const row = (path: string) => document.querySelector(`[data-path="${path}"]`) as HTMLElement;

describe("ProjectFiles", () => {
  it("shows closed folders' files only when open, and opens files", () => {
    const p = props();
    const { rerender } = render(<ProjectFiles {...p} />);
    expect(row("sections/intro.tex")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "sections" }));
    expect(p.onToggle).toHaveBeenCalledWith("sections");
    rerender(<ProjectFiles {...p} open={["sections"]} />);
    fireEvent.click(screen.getByRole("button", { name: "intro.tex" }));
    expect(p.onOpen).toHaveBeenCalledWith("sections/intro.tex");
    expect(screen.getByRole("button", { name: "main.tex" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("marks the open file when it has unsaved edits", () => {
    render(<ProjectFiles {...props({ dirty: true })} />);
    expect(within(row("main.tex")).getByRole("img", { name: "chưa lưu" })).toBeTruthy();
  });

  it("asks before deleting", async () => {
    const p = props();
    render(<ProjectFiles {...p} />);
    fireEvent.click(screen.getByRole("button", { name: "Xoá main.tex" }));
    const ask = screen.getByRole("group", { name: "Xoá tệp" });
    expect(within(ask).getByText("Xoá main.tex?")).toBeTruthy();
    fireEvent.click(within(ask).getByRole("button", { name: "Huỷ" }));
    expect(p.onDelete).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Xoá main.tex" }));
    fireEvent.click(within(screen.getByRole("group", { name: "Xoá tệp" })).getByRole("button", { name: "Xoá" }));
    expect(p.onDelete).toHaveBeenCalledWith("main.tex");
  });

  it("renames on Enter and shows a refusal", async () => {
    const p = props({ onRename: vi.fn(() => Promise.reject("exists")) });
    render(<ProjectFiles {...p} />);
    fireEvent.click(screen.getByRole("button", { name: "Đổi tên main.tex" }));
    const input = screen.getByRole("textbox", { name: "Tên mới cho main.tex" });
    fireEvent.change(input, { target: { value: "paper.tex" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(p.onRename).toHaveBeenCalledWith("main.tex", "paper.tex");
    expect(await screen.findByText("Đã có tệp hoặc thư mục tên này.")).toBeTruthy();
  });

  it("creates a file in the folder last clicked", () => {
    const p = props({ open: ["sections"] });
    render(<ProjectFiles {...p} />);
    fireEvent.click(screen.getByRole("button", { name: "sections" }));
    fireEvent.click(screen.getByRole("button", { name: "Tệp mới" }));
    const input = screen.getByRole("textbox", { name: "Tên tệp mới" });
    fireEvent.change(input, { target: { value: "method.tex" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(p.onNewFile).toHaveBeenCalledWith("sections/method.tex");
  });

  it("lists the outline and goes to a heading", () => {
    const p = props({ outline: [{ level: 2, title: "Giới thiệu", line: 12, label: null }] });
    render(<ProjectFiles {...p} />);
    fireEvent.click(screen.getByRole("button", { name: "Giới thiệu" }));
    expect(p.onGoto).toHaveBeenCalledWith(12);
  });
});
