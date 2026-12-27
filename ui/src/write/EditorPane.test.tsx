import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { EditorPane } from "./EditorPane";
import type { OpenFile } from "./useOpenFile";

function openFile(saveError: string | null): OpenFile {
  return {
    text: { status: "done", value: "text" },
    current: "text",
    dirty: false,
    saveError,
    edit: vi.fn(),
    save: vi.fn(() => Promise.resolve(true)),
    open: vi.fn(() => Promise.resolve(true)),
    discard: vi.fn(),
  };
}

describe("EditorPane", () => {
  it("says in one sentence that the original's file is not saved", () => {
    render(<EditorPane projectId="p" path="x_en.tex" file={openFile("read_only")} />);
    expect(screen.getByRole("alert").textContent).toBe("Chưa lưu: tệp này thuộc bản gốc nên chỉ đọc.");
  });

  it("gives other save errors after its prefix", () => {
    render(<EditorPane projectId="p" path="main.tex" file={openFile("disk full")} />);
    expect(screen.getByRole("alert").textContent).toBe("Chưa lưu được: disk full");
  });
});
