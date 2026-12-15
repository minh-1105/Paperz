import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { BlockEditor, type BlockEditorProps } from "./BlockEditor";

const view: BlockEditorProps["view"] = {
  placeholders: {
    M1: { kind: "math_inline", value: "E" },
    C1: { kind: "citation", value: "\\cite{vaswani}" },
  },
  placeholder_text: { C1: "[1]" },
};

function setup(props: Partial<BlockEditorProps> = {}) {
  const onSave = vi.fn();
  const onCancel = vi.fn();
  const utils = render(
    <BlockEditor
      initial="Năng lượng ⟦M1⟧ và ⟦C1⟧."
      source="Energy ⟦M1⟧ and ⟦C1⟧."
      view={view}
      saving={false}
      issues={[]}
      onSave={onSave}
      onCancel={onCancel}
      {...props}
    />,
  );
  return { onSave, onCancel, ...utils };
}

const save = () => screen.getByRole("button", { name: "Lưu" }) as HTMLButtonElement;

describe("BlockEditor", () => {
  it("shows placeholders as atoms that cannot be edited", () => {
    const { container } = setup();
    const atoms = container.querySelectorAll(".ProseMirror [data-placeholder]");
    expect(atoms).toHaveLength(2);
    expect(atoms[0]?.querySelector(".katex")).not.toBeNull();
    expect(atoms[0]?.getAttribute("contenteditable")).toBe("false");
    expect(atoms[1]?.textContent).toBe("[1]");
  });

  it("saves the text with its tokens", () => {
    const { onSave } = setup();
    fireEvent.click(save());
    expect(onSave).toHaveBeenCalledWith("Năng lượng ⟦M1⟧ và ⟦C1⟧.");
  });

  it("cannot save an empty text", () => {
    setup({ initial: "" });
    expect(save().disabled).toBe(true);
  });

  it("offers the missing placeholders and inserts one", () => {
    const { onSave } = setup({ initial: "", source: "Energy ⟦M1⟧." });
    const tray = screen.getByRole("group", { name: "Thiếu" });
    const button = tray.querySelector("button");
    expect(button).not.toBeNull();
    act(() => {
      fireEvent.click(button as HTMLButtonElement);
    });
    expect(screen.queryByRole("group", { name: "Thiếu" })).toBeNull();
    fireEvent.click(save());
    expect(onSave).toHaveBeenCalledWith("⟦M1⟧");
  });

  it("lists the issues of a refused save", () => {
    setup({ issues: [{ kind: "missing", id: "M1" }] });
    expect(screen.getByRole("alert").textContent).toContain("Thiếu");
  });

  it("cancels on Escape without letting the window see it", () => {
    const seen = vi.fn();
    window.addEventListener("keydown", seen);
    const { onCancel, container } = setup();
    const editor = container.querySelector(".ProseMirror") as HTMLElement;
    fireEvent.keyDown(editor, { key: "Escape" });
    window.removeEventListener("keydown", seen);
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(seen).not.toHaveBeenCalled();
  });

  it("saves on Ctrl+Enter", () => {
    const { onSave, container } = setup();
    const editor = container.querySelector(".ProseMirror") as HTMLElement;
    fireEvent.keyDown(editor, { key: "Enter", ctrlKey: true });
    expect(onSave).toHaveBeenCalledTimes(1);
  });
});
