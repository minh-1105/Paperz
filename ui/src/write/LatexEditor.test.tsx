import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import "../i18n";
import { LatexEditor } from "./LatexEditor";

function mount(value = "\\section{A}\ntext") {
  const onChange = vi.fn();
  const onSave = vi.fn();
  render(<LatexEditor value={value} onChange={onChange} onSave={onSave} label="main.tex" />);
  const content = document.querySelector(".cm-content") as HTMLElement;
  const view = EditorView.findFromDOM(content);
  if (!view) throw new Error("no editor");
  return { onChange, onSave, content, view };
}

describe("LatexEditor", () => {
  it("shows the text and reports changes", () => {
    const { onChange, content, view } = mount();
    expect(content.textContent).toContain("\\section{A}");
    expect(content.getAttribute("aria-label")).toBe("Mã nguồn main.tex");
    view.dispatch({ changes: { from: view.state.doc.length, insert: "!" } });
    expect(onChange).toHaveBeenLastCalledWith("\\section{A}\ntext!");
  });

  it("saves on Ctrl+S", () => {
    const { onSave, content } = mount();
    fireEvent.keyDown(content, { key: "s", code: "KeyS", ctrlKey: true });
    expect(onSave).toHaveBeenCalledTimes(1);
  });
});
