import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import { currentCompletions, startCompletion } from "@codemirror/autocomplete";
import "../i18n";
import { readProjectFile } from "../api/commands";
import type { FileEntry } from "../api/generated";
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

  const tree: FileEntry[] = [
    { path: "main.tex", kind: "file", size: 10 },
    { path: "sec/intro.tex", kind: "file", size: 10 },
    { path: "refs.bib", kind: "file", size: 10 },
    { path: "big.tex", kind: "file", size: 2 * 1024 * 1024 },
    { path: "x_en.tex", kind: "file", size: 10, read_only: true },
    { path: "img", kind: "dir", size: 0 },
    { path: "img/a.PNG", kind: "file", size: 10 },
    { path: "img/x_en.png", kind: "file", size: 10, read_only: true },
    { path: "main.pdf", kind: "file", size: 10 },
  ];

  const pane = (path: string, value = "\\") => (
    <EditorPane projectId="p" path={path} tree={tree} file={openFile(null, value)} />
  );

  it("reads the other .tex and .bib files for suggestions", async () => {
    read.mockImplementation((_, file) =>
      Promise.resolve(file === "refs.bib" ? "@article{k1, title={T}}" : "\\newcommand{\\R}{\\mathbb{R}}"),
    );
    render(pane("sec/intro.tex"));
    expect(read.mock.calls.map((c) => c[1]).sort()).toEqual(["main.tex", "refs.bib"]);
    await waitFor(() => expect(read.mock.results.every((r) => r.type === "return")).toBe(true));
    await Promise.resolve();
    const view = editor();
    view.dispatch({ selection: { anchor: 1 } });
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state).map((c) => c.label)).toContain("\\R"));
  });

  it("offers the project's images", async () => {
    read.mockResolvedValue("");
    render(pane("main.tex", "\\includegraphics{"));
    const view = editor();
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state).map((c) => c.label)).toEqual(["img/a.PNG"]));
  });

  it("offers the other .tex files, not the open one or the original's", async () => {
    read.mockResolvedValue("");
    render(pane("main.tex", "\\input{"));
    const view = editor();
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    startCompletion(view);
    await waitFor(() =>
      expect(currentCompletions(view.state).map((c) => c.label)).toEqual(["big.tex", "sec/intro.tex"]),
    );
  });

  it("keeps the other files' labels while they are read again", async () => {
    let finish: (text: string) => void = () => {};
    read.mockImplementation((_, file) =>
      file === "sec/intro.tex" ? new Promise((resolve) => (finish = resolve)) : Promise.resolve("\\label{in:main}"),
    );
    const more: FileEntry[] = [...tree, { path: "other.tex", kind: "file", size: 10 }];
    const { rerender } = render(
      <EditorPane projectId="p" path="sec/intro.tex" tree={more} file={openFile(null, "\\ref{")} />,
    );
    await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    await Promise.resolve();
    rerender(<EditorPane projectId="p" path="other.tex" tree={more} file={openFile(null, "\\ref{")} />);
    const view = editor();
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state).map((c) => c.label)).toContain("in:main"));
    finish("");
  });

  it("reads nothing for a file that gets no suggestions", async () => {
    read.mockResolvedValue("");
    render(<EditorPane projectId="p" path="refs.bib" tree={tree} file={openFile(null)} />);
    await Promise.resolve();
    expect(read).not.toHaveBeenCalled();
  });

  it("still opens when a file cannot be read", async () => {
    read.mockRejectedValue("too_large");
    render(pane("sec/intro.tex"));
    await waitFor(() => expect(read).toHaveBeenCalled());
    const view = editor();
    expect(screen.queryByRole("alert")).toBeNull();
    view.dispatch({ selection: { anchor: 1 } });
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state).map((c) => c.label)).toContain("\\textbf"));
  });
});
