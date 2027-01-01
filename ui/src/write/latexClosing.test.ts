import { afterEach, describe, expect, it } from "vitest";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap, runScopeHandlers } from "@codemirror/view";
import { defaultKeymap } from "@codemirror/commands";
import { latexSupport } from "./latexLanguage";
import { latexClosing } from "./latexClosing";

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

/** An editor holding `text`, the cursor at `|` (at the end when there is none). */
function editor(text: string): EditorView {
  const at = text.indexOf("|");
  const doc = at < 0 ? text : text.slice(0, at) + text.slice(at + 1);
  view = new EditorView({
    parent: document.body,
    state: EditorState.create({
      doc,
      selection: { anchor: at < 0 ? doc.length : at },
      extensions: [latexSupport(), latexClosing(), keymap.of(defaultKeymap)],
    }),
  });
  return view;
}

/** Types `chars` one at a time, as the browser would: the input handlers first. */
function type(v: EditorView, chars: string) {
  for (const ch of chars) {
    const { from, to } = v.state.selection.main;
    const insert = () => v.state.update({ changes: { from, to, insert: ch }, selection: { anchor: from + 1 }, userEvent: "input.type" });
    const handled = v.state.facet(EditorView.inputHandler).some((h) => h(v, from, to, ch, insert));
    if (!handled) v.dispatch(insert());
  }
}

function press(v: EditorView, key: string) {
  const handled = runScopeHandlers(v, new KeyboardEvent("keydown", { key }), "editor");
  if (!handled && key === "Enter") v.dispatch(v.state.replaceSelection("\n"));
}

/** The text with the cursor shown as `|`. */
function shown(v: EditorView): string {
  const doc = v.state.doc.toString();
  const head = v.state.selection.main.head;
  return doc.slice(0, head) + "|" + doc.slice(head);
}

describe("closing pairs", () => {
  it("closes braces, brackets, parentheses and dollars", () => {
    const v = editor("");
    type(v, "\\textbf{");
    expect(shown(v)).toBe("\\textbf{|}");
    const w = editor("a ");
    type(w, "$");
    expect(shown(w)).toBe("a $|$");
    const x = editor("");
    type(x, "[");
    expect(shown(x)).toBe("[|]");
    const y = editor("");
    type(y, "(");
    expect(shown(y)).toBe("(|)");
  });

  it("steps over the closing character it inserted", () => {
    const v = editor("");
    type(v, "\\emph{word}");
    expect(shown(v)).toBe("\\emph{word}|");
    const w = editor("a ");
    type(w, "$x$");
    expect(shown(w)).toBe("a $x$|");
  });

  it("deletes an empty pair with Backspace", () => {
    const v = editor("");
    type(v, "{");
    press(v, "Backspace");
    expect(shown(v)).toBe("|");
  });

  it("does not pair after a backslash, but does after a line break", () => {
    const v = editor("");
    type(v, "\\{");
    expect(shown(v)).toBe("\\{|");
    const w = editor("costs ");
    type(w, "\\$");
    expect(shown(w)).toBe("costs \\$|");
    const x = editor("");
    type(x, "\\[");
    expect(shown(x)).toBe("\\[|");
    const y = editor("a");
    type(y, "\\\\[");
    expect(shown(y)).toBe("a\\\\[|]");
  });

  it("does not pair quotes", () => {
    const v = editor("");
    type(v, "'\"");
    expect(shown(v)).toBe("'\"|");
  });
});

describe("closing environments on Enter", () => {
  it("adds an indented line and the matching \\end", () => {
    const v = editor("\\begin{itemize}|");
    press(v, "Enter");
    expect(shown(v)).toBe("\\begin{itemize}\n  |\n\\end{itemize}");
  });

  it("keeps the line's indent and allows arguments after the name", () => {
    const v = editor("  \\begin{tabular}{cc}|");
    press(v, "Enter");
    expect(shown(v)).toBe("  \\begin{tabular}{cc}\n    |\n  \\end{tabular}");
    const w = editor("\\begin{figure}[t]|");
    press(w, "Enter");
    expect(shown(w)).toBe("\\begin{figure}[t]\n  |\n\\end{figure}");
  });

  it("does not indent the document or verbatim text", () => {
    const v = editor("\\begin{document}|");
    press(v, "Enter");
    expect(shown(v)).toBe("\\begin{document}\n|\n\\end{document}");
    const w = editor("\\begin{verbatim}|");
    press(w, "Enter");
    expect(shown(w)).toBe("\\begin{verbatim}\n|\n\\end{verbatim}");
  });

  it("is a plain Enter when the environment is already closed", () => {
    const v = editor("\\begin{proof}|\nx\n\\end{proof}");
    press(v, "Enter");
    expect(shown(v)).toBe("\\begin{proof}\n|\nx\n\\end{proof}");
  });

  it("counts nested environments of the same name", () => {
    const v = editor("\\begin{itemize}|\n\\begin{itemize}\n\\end{itemize}");
    press(v, "Enter");
    expect(shown(v)).toBe("\\begin{itemize}\n  |\n\\end{itemize}\n\\begin{itemize}\n\\end{itemize}");
  });

  it("is a plain Enter when text follows the cursor or the line is no \\begin", () => {
    const v = editor("\\begin{itemize}| \\item a");
    press(v, "Enter");
    // CodeMirror's own Enter, which drops the space before the moved text.
    expect(shown(v)).toBe("\\begin{itemize}\n|\\item a");
    const w = editor("text|");
    press(w, "Enter");
    expect(shown(w)).toBe("text\n|");
  });
});
