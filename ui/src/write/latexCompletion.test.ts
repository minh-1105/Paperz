import { describe, expect, it } from "vitest";
import { CompletionContext, type Completion, type CompletionResult } from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { definedCommands, latexCompletionSource, type LatexCompletionOptions } from "./latexCompletion";
import type { ProjectSources } from "./projectSources";

/** Sources with `otherText` as the main file's text, and `extra` on top. */
const sources = (otherText = "", extra: Partial<ProjectSources> = {}): ProjectSources => ({
  texts: otherText ? [{ path: "main.tex", text: otherText }] : [],
  images: [],
  texFiles: [],
  ...extra,
});

const options = (project: ProjectSources = sources()): LatexCompletionOptions => ({
  describe: (key) => `d:${key}`,
  kindMark: (kind) => kind,
  args: (n) => `args:${n}`,
  project: () => project,
});

/** Runs the source with the cursor at `|` in `doc`. */
function run(
  doc: string,
  explicit = false,
  otherText: string | ProjectSources = "",
): { result: CompletionResult | null; text: string } {
  const pos = doc.indexOf("|");
  const text = doc.slice(0, pos) + doc.slice(pos + 1);
  const state = EditorState.create({ doc: text });
  const project = typeof otherText === "string" ? sources(otherText) : otherText;
  const result = latexCompletionSource(options(project))(new CompletionContext(state, pos, explicit));
  return { result: result as CompletionResult | null, text };
}

const labels = (doc: string, explicit = false, otherText: string | ProjectSources = "") =>
  run(doc, explicit, otherText).result?.options.map((o) => o.label) ?? null;

const option = (doc: string, label: string, otherText = ""): Completion | undefined =>
  run(doc, false, otherText).result?.options.find((o) => o.label === label);

/** The document after choosing `label` in `doc`. */
function applied(doc: string, label: string, project?: ProjectSources): string {
  const { result, text } = run(doc, false, project);
  const choice = result?.options.find((o) => o.label === label);
  if (!result || !choice) throw new Error(`no ${label}`);
  const view = new EditorView({ state: EditorState.create({ doc: text }) });
  const to = result.to ?? doc.indexOf("|");
  if (typeof choice.apply === "function") choice.apply(view, choice, result.from, to);
  else view.dispatch({ changes: { from: result.from, to, insert: choice.apply ?? choice.label } });
  const out = view.state.doc.toString();
  view.destroy();
  return out;
}

describe("latexCompletionSource", () => {
  it("offers commands after a backslash", () => {
    const { result } = run("a \\|");
    expect(result?.from).toBe(2);
    expect(labels("a \\|")).toEqual(expect.arrayContaining(["\\textbf", "\\begin{itemize}"]));
  });

  it("describes each option and gives its kind", () => {
    const bold = option("\\|", "\\textbf");
    expect(bold?.detail).toBe("d:textbf");
    expect(bold?.type).toBe("command");
    expect(option("\\|", "\\begin{itemize}")?.type).toBe("environment");
  });

  it("narrows by what is typed, leaving the order of letters to the fuzzy match", () => {
    const { result } = run("\\tbf|");
    expect(result?.from).toBe(0);
    expect(result?.options.map((o) => o.label)).toContain("\\textbf");
    expect(result?.validFor instanceof RegExp && result.validFor.test("\\textb")).toBe(true);
  });

  it("offers nothing in plain text unless asked", () => {
    expect(labels("hello|")).toBeNull();
    const { result } = run("hello|", true);
    expect(result?.from).toBe(5);
    expect(result?.options.map((o) => o.label)).toContain("\\textbf");
  });

  it("offers nothing after a line break \\\\", () => {
    expect(labels("a \\\\|")).toBeNull();
    expect(labels("a \\\\\\|")).toContain("\\textbf");
  });

  it("offers nothing in a comment", () => {
    expect(labels("% note \\|")).toBeNull();
    expect(labels("% note \\|", true)).toBeNull();
    expect(labels("50\\% and \\|")).toContain("\\textbf");
  });

  it("inserts a command with its braces", () => {
    expect(applied("see \\textb|", "\\textbf")).toBe("see \\textbf{}");
  });

  it("offers environments inside \\begin{", () => {
    const { result } = run("\\begin{fi|");
    expect(result?.from).toBe(7);
    expect(result?.options.map((o) => o.label)).toContain("figure");
    const out = applied("\\begin{fi|", "figure");
    expect(out.startsWith("\\begin{figure}\n")).toBe(true);
    expect(out.endsWith("\\end{figure}")).toBe(true);
  });

  it("does not double a closing brace", () => {
    // The range stays the typed name (the package filters by it); choosing takes the brace.
    const { result } = run("\\begin{fi|}");
    expect(result?.to ?? 9).toBe(9);
    const out = applied("\\begin{fi|}", "figure");
    expect(out).not.toContain("}}");
    expect(out.endsWith("\\end{figure}")).toBe(true);
  });

  it("adds commands the project defines", () => {
    const own = option("\\newcommand{\\R}{\\mathbb{R}}\n\\|", "\\R");
    expect(own?.type).toBe("project");
    const vect = option("\\|", "\\vect", "\\newcommand\\vect[1]{\\mathbf{#1}}");
    expect(vect?.type).toBe("project");
    expect(applied("\\newcommand\\vect[1]{x}\n\\ve|", "\\vect")).toBe("\\newcommand\\vect[1]{x}\n\\vect{}");
  });

  it("shows how many arguments a project command takes", () => {
    expect(option("\\newcommand\\pair[2]{(#1,#2)}\n\\|", "\\pair")?.detail).toBe("args:2");
    expect(option("\\newcommand{\\R}{x}\n\\|", "\\R")?.detail).toBeUndefined();
  });

  it("renames an environment and its end when choosing inside an existing name", () => {
    expect(applied("\\begin{|table}\nx\n\\end{table}", "figure")).toBe("\\begin{figure}\nx\n\\end{figure}");
    expect(applied("\\begin{ta|ble}\n\\begin{table}y\\end{table}\n\\end{table}", "figure")).toBe(
      "\\begin{figure}\n\\begin{table}y\\end{table}\n\\end{figure}",
    );
  });

  it("replaces the rest of a name that has no end", () => {
    const out = applied("\\begin{|tab}", "figure");
    expect(out.startsWith("\\begin{figure}\n")).toBe(true);
    expect(out.endsWith("\\end{figure}")).toBe(true);
    expect(out).not.toContain("tab}");
  });

  it("does not offer the name of a definition being typed", () => {
    expect(labels("\\newcommand\\fo|")).not.toContain("\\fo");
    expect(labels("\\newcommand{\\fo|}")).not.toContain("\\fo");
    expect(labels("\\newcommand{\\foo}{x}\n\\fo|")).toContain("\\foo");
  });

  it("keeps one entry for a redefined built-in", () => {
    const all = labels("\\renewcommand{\\vec}[1]{x}\n\\|") ?? [];
    expect(all.filter((l) => l === "\\vec")).toHaveLength(1);
    expect(option("\\renewcommand{\\vec}[1]{x}\n\\|", "\\vec")?.type).toBe("command");
  });

  it("ranks math commands first in math", () => {
    expect(option("$\\|$", "\\frac")?.boost).toBe(1);
    expect(option("$\\|$", "\\textbf")?.boost ?? 0).toBe(0);
    expect(option("\\|", "\\frac")?.boost ?? 0).toBe(0);
    expect(option("\\begin{align}\na &= \\|\n\\end{align}", "\\frac")?.boost).toBe(1);
  });

  it("does not let math run across a blank line", () => {
    expect(option("$$a\n\nb \\|$$", "\\frac")?.boost ?? 0).toBe(0);
  });
});

describe("latexCompletionSource inside braces", () => {
  const project = sources("", {
    texts: [
      { path: "sec/a.tex", text: "\\begin{figure}\\label{fig:a}\\end{figure}\n\\newcommand{\\foo}{x}" },
      { path: "refs.bib", text: "@article{k1, title={First}}\n@book{k2, title={Second}}" },
    ],
    images: ["img/a.png"],
    texFiles: ["main.tex", "ch/one.tex"],
  });

  it("offers labels of the open text and the project in \\ref", () => {
    const { result } = run("\\label{eq:b} \\ref{|", false, project);
    expect(result?.options.map((o) => o.label)).toEqual(["eq:b", "fig:a"]);
    expect(result?.options[1]?.detail).toBe("sec/a.tex");
    expect(labels("\\eqref{fi|", false, project)).toContain("fig:a");
  });

  it("does not offer the label being typed", () => {
    expect(labels("\\label{x} \\cref{fig:|", false, sources())).toEqual(["x"]);
  });

  it("offers citation keys with titles, after a comma too", () => {
    const { result } = run("\\citep[p.~2]{k1, |", false, project);
    expect(result?.from).toBe("\\citep[p.~2]{k1, ".length);
    expect(result?.options.map((o) => [o.label, o.detail])).toEqual([
      ["k1", "First"],
      ["k2", "Second"],
    ]);
  });

  it("keeps one closing brace when choosing before it", () => {
    expect(applied("\\cite{k|}", "k2", project)).toBe("\\cite{k2}");
  });

  it("offers nothing in a comment or after a line break", () => {
    expect(run("% \\ref{|", false, project).result).toBeNull();
    expect(labels("\\\\ref{|", false, project)).toBeNull();
  });

  it("replaces the whole key the cursor is in", () => {
    expect(applied("\\cite{a,k|ey,b}", "k2", project)).toBe("\\cite{a,k2,b}");
    expect(applied("\\ref{fi|g:old}", "fig:a", project)).toBe("\\ref{fig:a}");
  });

  it("filters by what was typed before the cursor, not the rest of the key", () => {
    // The package filters by `from..to`: the result must end at the cursor.
    const { result } = run("\\ref{fi|g:old}", false, project);
    expect(result?.to ?? "\\ref{fi".length).toBe("\\ref{fi".length);
  });

  it("offers commands, not keys, after a backslash in braces", () => {
    expect(labels("\\cite{\\te|", false, project)).toContain("\\textbf");
  });

  it("offers images and .tex paths", () => {
    expect(labels("\\includegraphics[width=3cm]{|", false, project)).toEqual(["img/a.png"]);
    expect(labels("\\input{|", false, project)).toEqual(["main.tex", "ch/one.tex"]);
    expect(labels("\\include{|", false, project)).toEqual(["main", "ch/one"]);
  });

  it("offers commands defined in any project file", () => {
    expect(labels("\\fo|", false, project)).toContain("\\foo");
  });
});

describe("definedCommands", () => {
  it("reads the usual ways of defining a command", () => {
    const text = [
      "\\newcommand{\\R}{\\mathbb{R}}",
      "\\renewcommand\\vect[1]{\\mathbf{#1}}",
      "\\providecommand{\\pair}[2]{(#1,#2)}",
      "\\DeclareMathOperator*{\\argmax}{arg\\,max}",
      "\\def\\x#1#2{#1#2}",
      "% \\newcommand{\\y}{y}",
    ].join("\n");
    expect(definedCommands(text)).toEqual([
      { name: "R", args: 0 },
      { name: "vect", args: 1 },
      { name: "pair", args: 2 },
      { name: "argmax", args: 0 },
      { name: "x", args: 2 },
    ]);
  });
});
