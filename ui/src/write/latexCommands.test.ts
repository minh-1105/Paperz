import { describe, expect, it } from "vitest";
import { snippet } from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import en from "../locales/en.json";
import vi from "../locales/vi.json";
import { LATEX_ENTRIES } from "./latexCommands";

const entry = (kind: "command" | "environment", name: string) =>
  LATEX_ENTRIES.find((e) => e.kind === kind && e.name === name);

describe("LATEX_ENTRIES", () => {
  it("has 200 to 300 entries with unique names per kind", () => {
    expect(LATEX_ENTRIES.length).toBeGreaterThanOrEqual(200);
    expect(LATEX_ENTRIES.length).toBeLessThanOrEqual(300);
    const ids = LATEX_ENTRIES.map((e) => `${e.kind}:${e.name}`);
    expect(new Set(ids).size).toBe(ids.length);
    const keys = LATEX_ENTRIES.map((e) => e.key);
    expect(new Set(keys).size).toBe(keys.length);
  });

  it("describes every entry in both languages", () => {
    const keys = LATEX_ENTRIES.map((e) => e.key).sort();
    for (const locale of [vi, en]) {
      const cmd = locale.write.cmd as Record<string, string>;
      expect(Object.keys(cmd).sort()).toEqual(keys);
      for (const key of keys) expect(cmd[key]?.trim()).toBeTruthy();
    }
  });

  it("covers the commands people forget most", () => {
    for (const name of [
      "textbf", "emph", "section", "subsection", "frac", "sqrt", "alpha", "cite", "ref",
      "label", "includegraphics", "caption", "footnote", "url",
    ]) {
      expect(entry("command", name), name).toBeDefined();
    }
    for (const name of ["itemize", "enumerate", "figure", "table", "tabular", "equation", "align"]) {
      expect(entry("environment", name), name).toBeDefined();
    }
  });

  it("inserts braces with the cursor inside", () => {
    expect(entry("command", "textbf")?.snippet).toBe("\\textbf{${}}");
    expect(entry("command", "frac")?.snippet).toBe("\\frac{${}}{${}}");
  });

  it("inserts the whole environment frame", () => {
    expect(entry("environment", "itemize")?.snippet.startsWith("\\begin{itemize}")).toBe(true);
    expect(entry("environment", "itemize")?.snippet.endsWith("\\end{itemize}")).toBe(true);
    for (const e of LATEX_ENTRIES.filter((x) => x.kind === "environment")) {
      expect(e.snippet, e.name).toContain(`\\begin{${e.name}}`);
      expect(e.snippet, e.name).toContain(`\\end{${e.name}}`);
    }
  });

  it("starts every command snippet with the command", () => {
    for (const e of LATEX_ENTRIES.filter((x) => x.kind === "command")) {
      expect(e.snippet.startsWith(`\\${e.name}`), e.name).toBe(true);
    }
  });

  it("marks math entries", () => {
    expect(entry("command", "frac")?.math).toBe(true);
    expect(entry("command", "alpha")?.math).toBe(true);
    expect(entry("command", "sum")?.math).toBe(true);
    expect(entry("command", "textbf")?.math).toBeFalsy();
  });

  it("inserts every snippet as written, fields left empty", () => {
    for (const e of LATEX_ENTRIES) {
      const view = new EditorView({ state: EditorState.create({ doc: "" }) });
      snippet(e.snippet)(view, { label: e.name }, 0, 0);
      // The template's own rules: fields go, `\{` / `\}` are braces, tabs are indent units.
      const expected = e.snippet
        .replace(/\$\{\d*\}/g, "")
        .replace(/\\([{}])/g, "$1")
        .replace(/^\t+/gm, (tabs) => "  ".repeat(tabs.length));
      expect(view.state.doc.toString(), e.name).toBe(expected);
      view.destroy();
    }
  });

  it("keeps the backslash of the name a definition asks for", () => {
    for (const name of ["newcommand", "renewcommand", "DeclareMathOperator"]) {
      const e = entry("command", name);
      if (!e) throw new Error(name);
      const view = new EditorView({ state: EditorState.create({ doc: "" }) });
      snippet(e.snippet)(view, { label: name }, 0, 0);
      expect(view.state.doc.toString()).toBe(`\\${name}{\\}{}`);
      view.destroy();
    }
  });

  it("says what \\arg, \\sim, \\text and \\hbar are", () => {
    expect(vi.write.cmd.arg).toContain("số phức");
    expect(en.write.cmd.arg).toContain("complex number");
    expect(vi.write.cmd.sim).not.toContain("tương đương");
    expect(vi.write.cmd.text).toContain("văn bản");
    expect(en.write.cmd.hbar).toContain("ℏ");
  });

  it("gives minipage and subfigure their width", () => {
    expect(entry("environment", "minipage")?.snippet.startsWith("\\begin{minipage}{${}}")).toBe(true);
    expect(entry("environment", "subfigure")?.snippet.startsWith("\\begin{subfigure}{${}}")).toBe(true);
  });
});
