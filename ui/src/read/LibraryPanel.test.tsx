import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { ImportXliff, PaperSummary, ProjectMeta } from "../api/generated";
import { LibraryPanel } from "./LibraryPanel";
import type { XliffApi } from "./XliffActions";

const paper: PaperSummary = {
  doc_id: "arxiv-1706.03762v7",
  title: "Attention Is All You Need",
  authors: ["Ashish Vaswani"],
  source_kind: "arxiv_latex",
  source_ref: "1706.03762v7",
  created_at: "2026-12-14T00:00:00Z",
  updated_at: "2026-12-14T00:00:00Z",
  translatable_blocks: 14,
  translated_blocks: 12,
  needs_review: 0,
};

const base = {
  selected: null,
  onSelect: () => {},
  onAdd: () => {},
  adding: false,
  projects: { status: "done" as const, value: [] as ProjectMeta[] },
  project: null,
  onProject: () => {},
  onNewProject: () => {},
  onRenamePaper: () => Promise.resolve(),
  onRenameProject: () => Promise.resolve(),
  onDeletePaper: () => Promise.resolve(),
  onDeleteProject: () => Promise.resolve(),
};

const thesis: ProjectMeta = {
  id: "luan-van",
  name: "Luận văn",
  created_at: "2026-12-16T00:00:00.000Z",
  main_file: "main.tex",
  engine: "xe_latex",
};

describe("LibraryPanel", () => {
  it("lists papers and reports the one clicked", () => {
    const onSelect = vi.fn();
    render(
      <LibraryPanel {...base} papers={{ status: "done", value: [paper] }} onSelect={onSelect} />,
    );
    fireEvent.click(screen.getByText("Attention Is All You Need"));
    expect(onSelect).toHaveBeenCalledWith("arxiv-1706.03762v7");
  });

  it("says when the library is empty", () => {
    render(<LibraryPanel {...base} papers={{ status: "done", value: [] }} />);
    expect(screen.getByText("Chưa có paper nào.")).toBeTruthy();
  });

  it("opens Add paper from the plus button", () => {
    const onAdd = vi.fn();
    render(<LibraryPanel {...base} papers={{ status: "done", value: [] }} onAdd={onAdd} />);
    fireEvent.click(screen.getByRole("button", { name: "Thêm paper" }));
    expect(onAdd).toHaveBeenCalledTimes(1);
  });

  it("deletes a paper only after asking, and says why it could not", async () => {
    const onDeletePaper = vi.fn(() => Promise.reject("busy"));
    render(
      <LibraryPanel
        {...base}
        papers={{ status: "done", value: [paper] }}
        onDeletePaper={onDeletePaper}
      />,
    );
    const more = () =>
      fireEvent.click(
        screen.getByRole("button", { name: "Đổi tên hoặc xoá Attention Is All You Need" }),
      );
    more();
    fireEvent.click(screen.getByRole("button", { name: "Xoá" }));
    expect(screen.getByText(/cùng 12 đoạn đã dịch/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Huỷ" }));
    expect(screen.queryByText(/cùng 12 đoạn đã dịch/)).toBeNull();
    expect(onDeletePaper).not.toHaveBeenCalled();
    more();
    fireEvent.click(screen.getByRole("button", { name: "Xoá" }));
    fireEvent.click(screen.getByRole("button", { name: "Xoá" }));
    expect(onDeletePaper).toHaveBeenCalledWith("arxiv-1706.03762v7");
    expect(await screen.findByText(/Đợi xong rồi thử lại/)).toBeTruthy();
  });

  it("saves a paper as XLIFF and reads one back, saying what it could not save", async () => {
    const first: ImportXliff = {
      saved: ["s1.b1"],
      unchanged: 2,
      conflicts: [{ id: "s1.b2", current: "Của bạn", edited: "Trong file" }],
      rejected: [{ id: "s1.b3", problem: { kind: "unreadable", problem: { kind: "unknown_code", code: "<ph Z1>" } } }],
    };
    const xliff: XliffApi = {
      save: vi.fn().mockResolvedValue(true),
      pick: vi.fn().mockResolvedValue("C:/a.xlf"),
      read: vi
        .fn<XliffApi["read"]>()
        .mockResolvedValueOnce(first)
        .mockResolvedValueOnce({ saved: ["s1.b2"], unchanged: 3, conflicts: [], rejected: [] }),
    };
    const onXliffRead = vi.fn();
    render(
      <LibraryPanel
        {...base}
        papers={{ status: "done", value: [paper] }}
        xliff={xliff}
        onXliffRead={onXliffRead}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Đổi tên hoặc xoá Attention Is All You Need" }));
    fireEvent.click(screen.getByRole("button", { name: "Lưu thành XLIFF" }));
    expect(xliff.save).toHaveBeenCalledWith("arxiv-1706.03762v7", "Attention Is All You Need");
    expect(await screen.findByText(/Đã lưu file XLIFF/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Đọc XLIFF" }));
    expect(await screen.findByText("Đã lưu 1 bản dịch trong file làm bản dịch của bạn.")).toBeTruthy();
    expect(xliff.read).toHaveBeenCalledWith("arxiv-1706.03762v7", "C:/a.xlf", []);
    expect(onXliffRead).toHaveBeenCalledWith("arxiv-1706.03762v7");
    expect(screen.getByText("s1.b3: mã <ph Z1> không thuộc đoạn này.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Thay bằng bản trong file" }));
    expect(xliff.read).toHaveBeenLastCalledWith("arxiv-1706.03762v7", "C:/a.xlf", ["s1.b2"]);
    expect(await screen.findByText("Đã lưu 1 bản dịch trong file làm bản dịch của bạn.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Thay bằng bản trong file" })).toBeNull();
  });

  it("says why an XLIFF file was not read", async () => {
    const xliff: XliffApi = {
      save: vi.fn().mockResolvedValue(false),
      pick: vi.fn().mockResolvedValue("C:/b.xlf"),
      read: vi.fn().mockRejectedValue("other_paper"),
    };
    render(<LibraryPanel {...base} papers={{ status: "done", value: [paper] }} xliff={xliff} />);
    fireEvent.click(screen.getByRole("button", { name: "Đổi tên hoặc xoá Attention Is All You Need" }));
    fireEvent.click(screen.getByRole("button", { name: "Đọc XLIFF" }));
    expect((await screen.findByRole("alert")).textContent).toBe("File này không được lưu từ bài này.");
  });

  it("renames a project", async () => {
    const onRenameProject = vi.fn(() => Promise.resolve());
    render(
      <LibraryPanel
        {...base}
        papers={{ status: "done", value: [] }}
        projects={{ status: "done", value: [thesis] }}
        onRenameProject={onRenameProject}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Đổi tên hoặc xoá Luận văn" }));
    fireEvent.click(screen.getByRole("button", { name: "Đổi tên" }));
    const field = screen.getByRole("textbox", { name: "Tên mới" }) as HTMLInputElement;
    expect(field.value).toBe("Luận văn");
    fireEvent.change(field, { target: { value: " Chương 1 " } });
    fireEvent.click(screen.getByRole("button", { name: "Lưu" }));
    expect(onRenameProject).toHaveBeenCalledWith("luan-van", "Chương 1");
    await vi.waitFor(() => expect(screen.queryByRole("textbox")).toBeNull());
  });

  it("lists the LaTeX projects, opens one and starts a new one", () => {
    const onProject = vi.fn();
    const onNewProject = vi.fn();
    render(
      <LibraryPanel
        {...base}
        papers={{ status: "done", value: [] }}
        projects={{ status: "done", value: [thesis] }}
        project="luan-van"
        onProject={onProject}
        onNewProject={onNewProject}
      />,
    );
    const item = screen.getByRole("button", { name: "Luận văn" });
    expect(item.className).toContain("on");
    fireEvent.click(item);
    expect(onProject).toHaveBeenCalledWith("luan-van");
    fireEvent.click(screen.getByRole("button", { name: "Dự án mới" }));
    expect(onNewProject).toHaveBeenCalled();
  });

  it("opens a .tex on the machine and says why it could not", async () => {
    const onOpenTex = vi.fn(() => Promise.reject("not_found"));
    render(<LibraryPanel {...base} papers={{ status: "done", value: [] }} onOpenTex={onOpenTex} />);
    fireEvent.click(screen.getByRole("button", { name: "Mở từ máy" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Mở file .tex…" }));
    expect(onOpenTex).toHaveBeenCalled();
    expect((await screen.findByRole("alert")).textContent).toContain("Không tìm thấy");
  });

  it("offers a file or a folder from the folder button", async () => {
    const onOpenTex = vi.fn(() => Promise.resolve());
    const onOpenFolder = vi.fn(() => Promise.reject("no_tex"));
    render(
      <LibraryPanel
        {...base}
        papers={{ status: "done", value: [] }}
        onOpenTex={onOpenTex}
        onOpenFolder={onOpenFolder}
      />,
    );
    const button = screen.getByRole("button", { name: "Mở từ máy" });
    expect(button.getAttribute("aria-haspopup")).toBe("menu");
    expect(screen.queryByRole("menu")).toBeNull();
    fireEvent.click(button);
    expect(screen.getAllByRole("menuitem").map((i) => i.textContent)).toEqual([
      "Mở file .tex…",
      "Mở folder…",
    ]);
    fireEvent.click(screen.getByRole("menuitem", { name: "Mở folder…" }));
    expect(onOpenFolder).toHaveBeenCalled();
    expect(onOpenTex).not.toHaveBeenCalled();
    expect(screen.queryByRole("menu")).toBeNull();
    expect((await screen.findByRole("alert")).textContent).toContain("Không tìm thấy file .tex");
  });

  it("moves through the open menu with arrows and closes it on Escape or a press outside", () => {
    render(
      <LibraryPanel
        {...base}
        papers={{ status: "done", value: [] }}
        onOpenTex={() => Promise.resolve()}
        onOpenFolder={() => Promise.resolve()}
      />,
    );
    const button = screen.getByRole("button", { name: "Mở từ máy" });
    fireEvent.click(button);
    const [file, folder] = screen.getAllByRole("menuitem") as [HTMLElement, HTMLElement];
    expect(document.activeElement).toBe(file);
    fireEvent.keyDown(file, { key: "ArrowDown" });
    expect(document.activeElement).toBe(folder);
    fireEvent.keyDown(folder, { key: "ArrowDown" });
    expect(document.activeElement).toBe(file);
    fireEvent.keyDown(file, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(button);
    fireEvent.click(button);
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("marks a project that pairs an original with its translation", () => {
    const pair: ProjectMeta = {
      ...thesis,
      id: "pair",
      name: "Cặp",
      disk_original: { tex: "D:\\p\\EN\\a.tex" },
    };
    render(
      <LibraryPanel
        {...base}
        papers={{ status: "done", value: [] }}
        projects={{ status: "done", value: [pair, { ...thesis, disk_original: null }] }}
      />,
    );
    const marks = screen.getAllByTitle("EN → VI");
    expect(marks).toHaveLength(1);
    expect(marks[0]?.textContent).toBe("EN → VI");
    expect(marks[0]?.closest("button")?.textContent).toContain("Cặp");
  });

  it("shows where a project opened from a folder is, and keeps its files on delete", () => {
    const mine = { ...thesis, folder: "D:\\Luận văn" };
    render(
      <LibraryPanel {...base} papers={{ status: "done", value: [] }} projects={{ status: "done", value: [mine] }} />,
    );
    expect(screen.getByRole("button", { name: "Luận văn" }).title).toBe("D:\\Luận văn");
    fireEvent.click(screen.getByRole("button", { name: "Đổi tên hoặc xoá Luận văn" }));
    fireEvent.click(screen.getByRole("button", { name: "Xoá" }));
    expect(screen.getByText(/Các tệp trong D:\\Luận văn vẫn giữ nguyên/)).toBeTruthy();
  });

  it("opens rename with a double-click on a paper's name", () => {
    render(<LibraryPanel {...base} papers={{ status: "done", value: [paper] }} />);
    fireEvent.doubleClick(screen.getByText("Attention Is All You Need"));
    const field = screen.getByRole("textbox") as HTMLInputElement;
    expect(field.value).toBe("Attention Is All You Need");
  });

  it("opens rename with F2 on a focused project row, and Enter saves it", async () => {
    const onRenameProject = vi.fn(() => Promise.resolve());
    render(
      <LibraryPanel
        {...base}
        papers={{ status: "done", value: [] }}
        projects={{ status: "done", value: [thesis] }}
        onRenameProject={onRenameProject}
      />,
    );
    const row = screen.getByText("Luận văn").closest("button") as HTMLButtonElement;
    row.focus();
    fireEvent.keyDown(row, { key: "F2" });
    const field = screen.getByRole("textbox") as HTMLInputElement;
    expect(field.value).toBe("Luận văn");
    fireEvent.change(field, { target: { value: "Luận văn mới" } });
    fireEvent.submit(field.closest("form") as HTMLFormElement);
    expect(onRenameProject).toHaveBeenCalledWith("luan-van", "Luận văn mới");
  });

  it("keeps the text typed when F2 is pressed again while renaming", () => {
    render(<LibraryPanel {...base} papers={{ status: "done", value: [paper] }} />);
    const row = screen.getByText("Attention Is All You Need").closest("button") as HTMLButtonElement;
    fireEvent.keyDown(row, { key: "F2" });
    const field = screen.getByRole("textbox") as HTMLInputElement;
    fireEvent.change(field, { target: { value: "Attention" } });
    fireEvent.keyDown(field, { key: "F2" });
    expect((screen.getByRole("textbox") as HTMLInputElement).value).toBe("Attention");
  });

  it("gives the more button the F2 hint", () => {
    render(<LibraryPanel {...base} papers={{ status: "done", value: [paper] }} />);
    const more = screen.getByRole("button", { name: /Attention Is All You Need/, expanded: false });
    act(() => more.focus());
    expect(screen.getByText("F2")).toBeTruthy();
  });
});
