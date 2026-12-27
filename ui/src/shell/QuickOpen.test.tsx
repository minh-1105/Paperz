import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import type { FileEntry, PaperSummary, ProjectMeta } from "../api/generated";
import { QuickOpen } from "./QuickOpen";
import type { QuickSources } from "./quickList";
import type { RecentEntry } from "./recent";

const paper = (doc_id: string, title: string): PaperSummary => ({
  doc_id,
  title,
  authors: [],
  source_kind: "arxiv_latex",
  source_ref: doc_id,
  created_at: "2026-12-14T00:00:00Z",
  updated_at: "2026-12-14T00:00:00Z",
  translatable_blocks: 1,
  translated_blocks: 0,
  needs_review: 0,
});

const project = (id: string, name: string): ProjectMeta => ({
  id,
  name,
  created_at: "2026-12-14T00:00:00.000Z",
  main_file: "main.tex",
  engine: "xe_latex",
});

const file = (path: string): FileEntry => ({ path, kind: "file", size: 1 });

function sources(recent: RecentEntry[] = []): Omit<QuickSources, "otherTrees"> {
  return {
    papers: [paper("p1", "Attention Is All You Need"), paper("p2", "Phương pháp mới")],
    projects: [project("thesis", "Thesis"), project("other", "Other")],
    openProject: { id: "thesis", tree: [file("main.tex")] },
    openPaper: null,
    recent,
  };
}

function setup(recent: RecentEntry[] = [], loadTree = vi.fn(() => Promise.resolve<FileEntry[]>([]))) {
  const onOpen = vi.fn();
  const onClose = vi.fn();
  render(
    <QuickOpen
      sources={sources(recent)}
      current={{ kind: "paper", id: "p1" }}
      loadTree={loadTree}
      onOpen={onOpen}
      onClose={onClose}
    />,
  );
  return { onOpen, onClose, loadTree, box: screen.getByRole("combobox") };
}

const optionNames = () => screen.queryAllByRole("option").map((o) => o.textContent ?? "");

describe("QuickOpen", () => {
  it("marks a project that pairs an original with its translation", () => {
    const from = sources();
    const pair: ProjectMeta = {
      ...project("pair", "Pair"),
      disk_original: { tex: "D:\\p\\EN\\a.tex" },
    };
    render(
      <QuickOpen
        sources={{ ...from, projects: [...from.projects, pair] }}
        current={null}
        loadTree={() => Promise.resolve([])}
        onOpen={() => {}}
        onClose={() => {}}
      />,
    );
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "Pair" } });
    expect(screen.getByTitle("EN → VI").closest("li")?.textContent).toContain("Pair");
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "Thesis" } });
    expect(screen.queryByTitle("EN → VI")).toBeNull();
  });

  it("shows the previous item first with an empty query and leaves out the open one", () => {
    setup([
      { kind: "paper", id: "p1" },
      { kind: "paper", id: "p2" },
    ]);
    const names = optionNames();
    expect(names[0]).toContain("Phương pháp mới");
    expect(names.some((n) => n.includes("Attention"))).toBe(false);
    expect(document.activeElement).toBe(screen.getByRole("combobox"));
  });

  it("filters as you type and opens the row picked with the arrows", () => {
    const { onOpen, onClose, box } = setup();
    fireEvent.change(box, { target: { value: "t" } });
    expect(optionNames().length).toBeGreaterThan(1);
    fireEvent.change(box, { target: { value: "e" } });
    const second = optionNames()[1];
    fireEvent.keyDown(box, { key: "ArrowDown" });
    expect(screen.getAllByRole("option")[1]?.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(box, { key: "Enter" });
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(second).toContain(onOpen.mock.calls[0]?.[0].name);
    expect(onClose).toHaveBeenCalled();
  });

  it("wraps around with the arrows", () => {
    const { box } = setup();
    fireEvent.change(box, { target: { value: "e" } });
    const count = screen.getAllByRole("option").length;
    fireEvent.keyDown(box, { key: "ArrowUp" });
    expect(screen.getAllByRole("option")[count - 1]?.getAttribute("aria-selected")).toBe("true");
  });

  it("Esc closes only quick open", () => {
    const outer = vi.fn();
    window.addEventListener("keydown", outer);
    const { onClose, box } = setup();
    fireEvent.keyDown(box, { key: "Escape" });
    window.removeEventListener("keydown", outer);
    expect(onClose).toHaveBeenCalled();
    expect(outer).not.toHaveBeenCalled();
  });

  it("checks another project's recent files and lists them once they are known", async () => {
    let answer: (tree: FileEntry[]) => void = () => {};
    const loadTree = vi.fn(
      () =>
        new Promise<FileEntry[]>((resolve) => {
          answer = resolve;
        }),
    );
    setup([{ kind: "file", id: "notes.tex", projectId: "other" }], loadTree);
    expect(loadTree).toHaveBeenCalledWith("other");
    expect(loadTree).toHaveBeenCalledTimes(1);
    expect(optionNames().some((n) => n.includes("notes.tex"))).toBe(false);
    await act(async () => answer([file("notes.tex")]));
    expect(optionNames()[0]).toContain("notes.tex");
  });

  it("selects the first row again when other projects' files arrive", async () => {
    let answer: (tree: FileEntry[]) => void = () => {};
    const loadTree = vi.fn(
      () =>
        new Promise<FileEntry[]>((resolve) => {
          answer = resolve;
        }),
    );
    const { box } = setup(
      [
        { kind: "file", id: "notes.tex", projectId: "other" },
        { kind: "paper", id: "p2" },
      ],
      loadTree,
    );
    fireEvent.keyDown(box, { key: "ArrowDown" });
    await act(async () => answer([file("notes.tex")]));
    const options = screen.getAllByRole("option");
    expect(options[0]?.textContent).toContain("notes.tex");
    expect(options[0]?.getAttribute("aria-selected")).toBe("true");
  });

  it("one Esc closes quick open and not a menu still listening", () => {
    const menu = vi.fn();
    document.addEventListener("keydown", menu, true);
    const { onClose, box } = setup();
    fireEvent.keyDown(box, { key: "Escape" });
    document.removeEventListener("keydown", menu, true);
    expect(onClose).toHaveBeenCalled();
    expect(menu).not.toHaveBeenCalled();
  });

  it("keeps the rest of the list when a project cannot be read", async () => {
    const loadTree = vi.fn(() => Promise.reject(new Error("gone")));
    setup(
      [
        { kind: "file", id: "notes.tex", projectId: "other" },
        { kind: "paper", id: "p2" },
      ],
      loadTree,
    );
    await act(async () => {});
    expect(optionNames()[0]).toContain("Phương pháp mới");
  });

  it("gives focus back to where it was when it closes", () => {
    render(<button type="button">editor</button>);
    const editor = screen.getByRole("button", { name: "editor" });
    editor.focus();
    const view = render(
      <QuickOpen
        sources={sources()}
        current={null}
        loadTree={() => Promise.resolve([])}
        onOpen={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    expect(document.activeElement).toBe(screen.getByRole("combobox"));
    view.unmount();
    expect(document.activeElement).toBe(editor);
  });

  it("scrolls the selected row into view", () => {
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    const { box } = setup();
    fireEvent.change(box, { target: { value: "e" } });
    scroll.mockClear();
    fireEvent.keyDown(box, { key: "ArrowUp" });
    const options = screen.getAllByRole("option");
    expect(scroll).toHaveBeenCalledWith({ block: "nearest" });
    expect(scroll.mock.contexts.at(-1)).toBe(options[options.length - 1]);
  });

  it("does not open a row on the Enter that ends a word being composed", () => {
    const { onOpen, box } = setup();
    fireEvent.change(box, { target: { value: "phuong" } });
    fireEvent.keyDown(box, { key: "Enter", isComposing: true });
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("says when nothing matches", () => {
    const { box } = setup();
    fireEvent.change(box, { target: { value: "zzzz" } });
    expect(screen.queryAllByRole("option")).toHaveLength(0);
    expect(screen.getByText("Không tìm thấy")).toBeTruthy();
  });

  it("opens a row on click", () => {
    const { onOpen, box } = setup();
    fireEvent.change(box, { target: { value: "phuong" } });
    fireEvent.click(screen.getByRole("option"));
    expect(onOpen.mock.calls[0]?.[0]).toMatchObject({ kind: "paper", id: "p2" });
  });
});
