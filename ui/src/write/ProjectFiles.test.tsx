import { fireEvent, render, screen, within } from "@testing-library/react";
import type { ComponentProps } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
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
  beforeEach(() => localStorage.clear());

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

  it("marks the original's entries read-only and offers no rename or delete for them", () => {
    const value: FileEntry[] = [
      { path: "x_en.tex", kind: "file", size: 5, read_only: true },
      { path: "x_vi.tex", kind: "file", size: 5, read_only: false },
    ];
    render(<ProjectFiles {...props({ tree: { status: "done", value }, file: "x_vi.tex" })} />);
    expect(within(row("x_en.tex")).getByRole("img", { name: "chỉ đọc" })).toBeTruthy();
    expect(within(row("x_vi.tex")).queryByRole("img", { name: "chỉ đọc" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Đổi tên x_en.tex" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Xoá x_en.tex" })).toBeNull();
    expect(screen.getByRole("button", { name: "Đổi tên x_vi.tex" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Xoá x_vi.tex" })).toBeTruthy();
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
    expect(p.onGoto).toHaveBeenCalledWith(12, 0);
  });

  const headings = [{ level: 2 as const, title: "Giới thiệu", line: 1, label: null }];

  it("stacks the tree and the outline with a separator, at the stored split", () => {
    localStorage.setItem("paperz.filesOutlineSplit", "0.7");
    render(<ProjectFiles {...props({ outline: headings })} />);
    const handle = screen.getByRole("separator", { name: "Chia khung tệp và dàn ý" });
    expect(handle.getAttribute("aria-orientation")).toBe("horizontal");
    expect(handle.getAttribute("aria-valuenow")).toBe("70");
    expect(screen.getByRole("button", { name: "main.tex" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Giới thiệu" })).toBeTruthy();
  });

  it("keeps the split within bounds and remembers a new one", () => {
    localStorage.setItem("paperz.filesOutlineSplit", "nonsense");
    const view = render(<ProjectFiles {...props({ outline: headings })} />);
    const handle = () => screen.getByRole("separator");
    expect(handle().getAttribute("aria-valuenow")).toBe("50");
    fireEvent.keyDown(handle(), { key: "ArrowDown" });
    expect(localStorage.getItem("paperz.filesOutlineSplit")).toBe("0.55");
    view.unmount();
    localStorage.setItem("paperz.filesOutlineSplit", "0.99");
    render(<ProjectFiles {...props({ outline: headings })} />);
    expect(handle().getAttribute("aria-valuenow")).toBe("85");
  });

  it("collapses the outline and remembers it", () => {
    const view = render(<ProjectFiles {...props({ outline: headings })} />);
    const collapse = screen.getByRole("button", { name: "Thu gọn dàn ý" });
    expect(collapse.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(collapse);
    expect(screen.queryByRole("button", { name: "Giới thiệu" })).toBeNull();
    expect(screen.queryByRole("separator")).toBeNull();
    expect(localStorage.getItem("paperz.filesOutlineCollapsed")).toBe("1");
    view.unmount();
    render(<ProjectFiles {...props({ outline: headings })} />);
    expect(screen.queryByRole("button", { name: "Giới thiệu" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Mở dàn ý" }));
    expect(screen.getByRole("button", { name: "Giới thiệu" })).toBeTruthy();
    expect(localStorage.getItem("paperz.filesOutlineCollapsed")).toBe("0");
  });

  it("shows only the tree without an outline", () => {
    render(<ProjectFiles {...props()} />);
    expect(screen.queryByRole("separator")).toBeNull();
    expect(screen.queryByText("Dàn ý tệp")).toBeNull();
  });
});
