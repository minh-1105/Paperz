import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import { currentCompletions, startCompletion } from "@codemirror/autocomplete";
import "../i18n";
import { readProjectFile } from "../api/commands";
import { EditorPane } from "./EditorPane";

vi.mock("../api/commands", () => ({ readProjectFile: vi.fn() }));
import type { OpenFile } from "./useOpenFile";

function openFile(saveError: string | null, value = "text"): OpenFile {
  return {
    text: { status: "done", value },
    current: value,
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

describe("EditorPane suggestions", () => {
  const read = vi.mocked(readProjectFile);
  beforeEach(() => {
    read.mockReset();
  });

  const editor = () => {
    const view = EditorView.findFromDOM(document.querySelector(".cm-content") as HTMLElement);
    if (!view) throw new Error("no editor");
    return view;
  };

  it("reads the main file for definitions", async () => {
    read.mockResolvedValue("\\newcommand{\\R}{\\mathbb{R}}");
    render(<EditorPane projectId="p" path="sec/intro.tex" mainFile="main.tex" file={openFile(null, "\\")} />);
    expect(read).toHaveBeenCalledWith("p", "main.tex");
    await waitFor(() => expect(read.mock.results[0]?.type).toBe("return"));
    await Promise.resolve();
    const view = editor();
    view.dispatch({ selection: { anchor: 1 } });
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state).map((c) => c.label)).toContain("\\R"));
  });

  it("does not read the main file when it is the open one", () => {
    render(<EditorPane projectId="p" path="main.tex" mainFile="main.tex" file={openFile(null)} />);
    expect(read).not.toHaveBeenCalled();
  });

  it("still opens when the main file cannot be read", async () => {
    read.mockRejectedValue("too_large");
    render(<EditorPane projectId="p" path="sec/intro.tex" mainFile="main.tex" file={openFile(null, "\\")} />);
    await waitFor(() => expect(read).toHaveBeenCalled());
    const view = editor();
    expect(screen.queryByRole("alert")).toBeNull();
    view.dispatch({ selection: { anchor: 1 } });
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state).map((c) => c.label)).toContain("\\textbf"));
  });
});
