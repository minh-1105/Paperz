import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { ProjectMeta } from "../api/generated";
import { NewProject } from "./NewProject";

const meta: ProjectMeta = {
  id: "luan-van",
  name: "Luận văn",
  created_at: "2026-12-16T00:00:00.000Z",
  main_file: "main.tex",
  engine: "xe_latex",
};

describe("NewProject", () => {
  it("creates a XeLaTeX project by default and opens it", async () => {
    const onCreate = vi.fn(() => Promise.resolve(meta));
    const onDone = vi.fn();
    render(<NewProject onCreate={onCreate} onDone={onDone} />);
    const create = screen.getByRole("button", { name: "Tạo" }) as HTMLButtonElement;
    expect(create.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Tên dự án"), { target: { value: " Luận văn " } });
    fireEvent.click(create);
    expect(onCreate).toHaveBeenCalledWith("Luận văn", "xe_latex");
    await vi.waitFor(() => expect(onDone).toHaveBeenCalledWith(meta));
  });

  it("shows a failure and lets you try again", async () => {
    const onCreate = vi.fn(() => Promise.reject("disk full"));
    render(<NewProject onCreate={onCreate} onDone={() => {}} />);
    fireEvent.change(screen.getByLabelText("Tên dự án"), { target: { value: "Notes" } });
    fireEvent.change(screen.getByLabelText("Bộ biên dịch"), { target: { value: "pdf_latex" } });
    fireEvent.keyDown(screen.getByLabelText("Tên dự án"), { key: "Enter" });
    expect(onCreate).toHaveBeenCalledWith("Notes", "pdf_latex");
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Tạo" }) as HTMLButtonElement).disabled).toBe(false);
  });
});
