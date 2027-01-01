import { fireEvent, render, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import {
  acceptCompletion,
  completionStatus,
  currentCompletions,
  setSelectedCompletion,
  startCompletion,
} from "@codemirror/autocomplete";
import "../i18n";
import { act } from "react";
import { LatexEditor, markedLines, type ErrorMark } from "./LatexEditor";
import { setMathPreview } from "./mathPreviewSetting";
import { EDITOR_FONT_DEFAULT, setEditorFontSize } from "./editorFontSetting";

function mount(value = "\\section{A}\ntext", marks?: ErrorMark[], otherText?: string) {
  const onChange = vi.fn();
  const onSave = vi.fn();
  const onCompile = vi.fn();
  const utils = render(
    <LatexEditor
      value={value}
      onChange={onChange}
      onSave={onSave}
      onCompile={onCompile}
      marks={marks}
      project={otherText ? { texts: [{ path: "main.tex", text: otherText }], images: [], texFiles: [] } : undefined}
      label="main.tex"
    />,
  );
  const content = document.querySelector(".cm-content") as HTMLElement;
  const view = EditorView.findFromDOM(content);
  if (!view) throw new Error("no editor");
  return { onChange, onSave, onCompile, content, view, utils };
}

const labels = (view: EditorView) => currentCompletions(view.state).map((c) => c.label);

describe("LatexEditor suggestions", () => {
  it("opens suggestions after a backslash, with descriptions", async () => {
    const { view } = mount("");
    view.dispatch({ changes: { from: 0, insert: "\\textb" }, selection: { anchor: 6 }, userEvent: "input.type" });
    await waitFor(() => expect(labels(view)).toContain("\\textbf"));
    await waitFor(() => expect(document.querySelector(".cm-tooltip-autocomplete")).not.toBeNull());
    const list = document.querySelector(".cm-tooltip-autocomplete") as HTMLElement;
    expect(list.textContent).toContain("chữ đậm");
    expect(list.querySelector("[role=listbox]")?.getAttribute("aria-label")).toBe("Gợi ý lệnh LaTeX");
  });

  it("has no suggestions when read-only", () => {
    render(<LatexEditor value="\\te" onChange={vi.fn()} onSave={vi.fn()} label="x_en.tex" readOnly />);
    const view = EditorView.findFromDOM(document.querySelector(".cm-content") as HTMLElement);
    if (!view) throw new Error("no editor");
    startCompletion(view);
    expect(completionStatus(view.state)).toBeNull();
  });

  /** Picks `label` from the open list and accepts it. */
  async function choose(view: EditorView, label: string) {
    await waitFor(() => expect(labels(view)).toContain(label));
    view.dispatch({ effects: setSelectedCompletion(labels(view).indexOf(label)) });
    // The package ignores a choice in the first 75 ms after the list opens (`interactionDelay`).
    await new Promise((r) => setTimeout(r, 100));
    expect(acceptCompletion(view)).toBe(true);
  }

  const type = (view: EditorView, text: string) => {
    const at = view.state.selection.main.head;
    view.dispatch({ changes: { from: at, insert: text }, selection: { anchor: at + text.length }, userEvent: "input.type" });
  };

  it("lists environments before a closing brace and does not double it", async () => {
    const { view } = mount("\\begin{fi}");
    view.dispatch({ selection: { anchor: 9 } });
    startCompletion(view);
    await choose(view, "figure");
    const text = view.state.doc.toString();
    expect(text.startsWith("\\begin{figure}\n")).toBe(true);
    expect(text).not.toContain("}}");
    expect(text.endsWith("\\end{figure}")).toBe(true);
  });

  it("asks for the environment after \\begin", async () => {
    const { view } = mount("");
    type(view, "\\begi");
    await choose(view, "\\begin");
    await waitFor(() => expect(labels(view)).toContain("itemize"));
    await choose(view, "itemize");
    expect(view.state.doc.toString()).toBe("\\begin{itemize}\n  \\item \n\\end{itemize}");
  });

  it("closes a list opened with Ctrl+Space once plain text is typed", async () => {
    const { view, content } = mount("abc ");
    view.dispatch({ selection: { anchor: 4 } });
    fireEvent.keyDown(content, { key: " ", code: "Space", ctrlKey: true });
    await waitFor(() => expect(labels(view)).toContain("\\textbf"));
    type(view, "h");
    await waitFor(() => expect(completionStatus(view.state)).toBeNull());
    await new Promise((r) => setTimeout(r, 250));
    expect(completionStatus(view.state)).toBeNull();
    fireEvent.keyDown(content, { key: "Enter", code: "Enter" });
    expect(view.state.doc.toString()).toBe("abc h\n");
  });

  it("makes a new line on Enter after a whole command with nothing to fill", async () => {
    const { view, content } = mount("");
    type(view, "\\hline");
    await waitFor(() => expect(labels(view)).toContain("\\hline"));
    fireEvent.keyDown(content, { key: "Enter", code: "Enter" });
    expect(view.state.doc.toString()).toBe("\\hline\n");
  });

  it("leaves the braces with Tab after the last field", async () => {
    const { view, content } = mount("");
    type(view, "\\textb");
    await choose(view, "\\textbf");
    type(view, "x");
    fireEvent.keyDown(content, { key: "Tab", code: "Tab" });
    expect(view.state.doc.toString()).toBe("\\textbf{x}");
    expect(view.state.selection.main.head).toBe(10);
  });

  it("moves through the fields of \\frac with Tab", async () => {
    const { view, content } = mount("");
    type(view, "\\fra");
    await choose(view, "\\frac");
    type(view, "a");
    fireEvent.keyDown(content, { key: "Tab", code: "Tab" });
    type(view, "b");
    fireEvent.keyDown(content, { key: "Tab", code: "Tab" });
    expect(view.state.doc.toString()).toBe("\\frac{a}{b}");
    expect(view.state.selection.main.head).toBe(11);
  });

  it("lists labels inside the braces once \\ref is chosen", async () => {
    const { view } = mount("", undefined, "\\label{fig:one}");
    view.dispatch({ changes: { from: 0, insert: "\\ref" }, selection: { anchor: 4 }, userEvent: "input.type" });
    await choose(view, "\\ref");
    expect(view.state.doc.toString()).toBe("\\ref{}");
    await waitFor(() => expect(labels(view)).toEqual(["fig:one"]));
  });

  it("offers commands from other project files", async () => {
    const { view } = mount("\\", undefined, "\\newcommand{\\R}{x}");
    view.dispatch({ selection: { anchor: 1 } });
    startCompletion(view);
    await waitFor(() => expect(labels(view)).toContain("\\R"));
  });
});

describe("LatexEditor", () => {
  it("shows the text and reports changes", () => {
    const { onChange, content, view } = mount();
    expect(content.textContent).toContain("\\section{A}");
    expect(content.getAttribute("aria-label")).toBe("Mã nguồn main.tex");
    view.dispatch({ changes: { from: view.state.doc.length, insert: "!" } });
    expect(onChange).toHaveBeenLastCalledWith("\\section{A}\ntext!");
  });

  it("opens a read-only file that cannot be edited", () => {
    const onChange = vi.fn();
    render(<LatexEditor value="text" onChange={onChange} onSave={vi.fn()} label="x_en.tex" readOnly />);
    const content = document.querySelector(".cm-content") as HTMLElement;
    const view = EditorView.findFromDOM(content);
    expect(view?.state.readOnly).toBe(true);
    expect(content.getAttribute("aria-readonly")).toBe("true");
    // No change gets in, whatever makes it; the text can still be read, searched and copied.
    view?.dispatch({ changes: { from: 0, insert: "x" }, userEvent: "input.type" });
    expect(view?.state.doc.toString()).toBe("text");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("saves on Ctrl+S", () => {
    const { onSave, content } = mount();
    fireEvent.keyDown(content, { key: "s", code: "KeyS", ctrlKey: true });
    expect(onSave).toHaveBeenCalledTimes(1);
  });

  it("compiles on Ctrl+Enter", () => {
    const { onCompile, onSave, content } = mount();
    fireEvent.keyDown(content, { key: "Enter", code: "Enter", ctrlKey: true });
    expect(onCompile).toHaveBeenCalledTimes(1);
    expect(onSave).not.toHaveBeenCalled();
  });

  it("marks error lines in the gutter, ignoring lines past the end", () => {
    const { view } = mount("a\nb\nc", [
      { line: 2, message: "Undefined control sequence." },
      { line: 9, message: "Past the end." },
    ]);
    expect(markedLines(view.state)).toEqual([2]);
    const shown = [...document.querySelectorAll<HTMLElement>(".cm-error-gutter .cm-error-mark")];
    expect(shown.filter((el) => el.style.visibility !== "hidden")).toHaveLength(1);
    // The mark follows its line when text is added above.
    view.dispatch({ changes: { from: 0, insert: "x\n" } });
    expect(markedLines(view.state)).toEqual([3]);
  });

  it("closes \\begin{…} on Enter, but not in a read-only file", () => {
    const { view, content } = mount("\\begin{itemize}");
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    fireEvent.keyDown(content, { key: "Enter", code: "Enter" });
    expect(view.state.doc.toString()).toBe("\\begin{itemize}\n  \n\\end{itemize}");
    expect(view.state.languageDataAt("closeBrackets", 0)).toHaveLength(1);

    render(<LatexEditor value="\\begin{itemize}" onChange={vi.fn()} onSave={vi.fn()} label="x_en.tex" readOnly />);
    const views = [...document.querySelectorAll(".cm-content")].map((el) => EditorView.findFromDOM(el as HTMLElement));
    const other = views[views.length - 1];
    if (!other) throw new Error("no editor");
    expect(other.state.languageDataAt("closeBrackets", 0)).toHaveLength(0);
  });

  it("writes each error at the end of its line, and keeps it there while typing", () => {
    const { view } = mount("a\nb\nc", [
      { line: 2, message: "Undefined control sequence." },
      { line: 2, message: "Missing $ inserted." },
    ]);
    const notes = () => [...document.querySelectorAll<HTMLElement>(".cm-line .cm-error-note")];
    expect(notes()).toHaveLength(1);
    const note = notes()[0];
    if (!note) throw new Error("no note");
    expect(note.closest(".cm-line")?.textContent).toMatch(/^b/);
    expect(note.title).toBe("Undefined control sequence. · Missing $ inserted.");
    expect(note.textContent).toBe("Lỗi biên dịch: Undefined control sequence. · Missing $ inserted.");
    // Typed at the end of the line, the text goes before the note.
    view.dispatch({ changes: { from: 3, insert: "xyz" } });
    expect(view.state.doc.line(2).text).toBe("bxyz");
    expect(notes()[0]?.closest(".cm-line")?.textContent).toMatch(/^bxyz/);
  });

  it("clears the notes when the next compile has no errors", () => {
    const { utils } = mount("a\nb", [{ line: 1, message: "Oops." }]);
    expect(document.querySelectorAll(".cm-error-note")).toHaveLength(1);
    utils.rerender(<LatexEditor value="a\nb" onChange={vi.fn()} onSave={vi.fn()} marks={[]} label="main.tex" />);
    expect(document.querySelectorAll(".cm-error-note")).toHaveLength(0);
    expect(document.querySelectorAll(".cm-error-gutter .cm-error-mark:not([style*=hidden])")).toHaveLength(0);
  });

  it("reports the cursor's line", () => {
    const onCursor = vi.fn();
    render(
      <LatexEditor value={"a\nb\nc"} onChange={() => {}} onSave={() => {}} onCursor={onCursor} label="x.tex" />,
    );
    const views = [...document.querySelectorAll(".cm-content")].map((el) => EditorView.findFromDOM(el as HTMLElement));
    const view = views[views.length - 1];
    view?.dispatch({ selection: { anchor: 4 } });
    expect(onCursor).toHaveBeenLastCalledWith(3);
  });
});

describe("LatexEditor font size", () => {
  it("sets the chosen size on the editor, also in an open one", () => {
    mount();
    const host = document.querySelector(".latex-editor") as HTMLElement;
    expect(host.style.getPropertyValue("--editor-font-size")).toBe("13.5px");
    act(() => setEditorFontSize(16));
    expect(host.style.getPropertyValue("--editor-font-size")).toBe("16px");
    act(() => setEditorFontSize(EDITOR_FONT_DEFAULT));
  });
});

describe("LatexEditor math preview", () => {
  it("previews math at the cursor, and goes when turned off in an open editor", () => {
    const { view } = mount("a $x^2$");
    view.dispatch({ selection: { anchor: 4 } });
    // The box itself is the tooltip, so the theme's rules on `.cm-tooltip.cm-math-preview` apply.
    expect(document.querySelector(".cm-tooltip.cm-math-preview")).not.toBeNull();
    act(() => setMathPreview(false));
    expect(document.querySelector(".cm-math-preview")).toBeNull();
    act(() => setMathPreview(true));
    view.dispatch({ selection: { anchor: 5 } });
    expect(document.querySelector(".cm-math-preview")).not.toBeNull();
  });
});
