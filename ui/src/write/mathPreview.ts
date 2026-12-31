/** A preview of the math at the cursor: a small box above the line, drawn by KaTeX. Esc hides
 *  it until the cursor leaves that math; its button turns the preview off for good. */
import katex from "katex";
import { Prec, StateEffect, StateField, type EditorState, type Extension } from "@codemirror/state";
import { keymap, showTooltip, type EditorView, type Tooltip } from "@codemirror/view";
import { paragraphAround } from "./latexCompletion";
import { mathRanges } from "./latexLanguage";

export interface MathAtCursor {
  /** The math's range in the text, delimiters included. */
  from: number;
  to: number;
  /** What KaTeX draws. */
  latex: string;
  display: boolean;
}

/** Environments KaTeX has no top-level form of, drawn through the one it has. */
const WRAP: Record<string, string> = {
  align: "aligned",
  flalign: "aligned",
  alignat: "aligned",
  eqnarray: "aligned",
  gather: "gathered",
  multline: "gathered",
};

/** What KaTeX should draw for one math range (delimiters included). */
function bodyOf(math: string): { latex: string; display: boolean } {
  if (math.startsWith("$$")) return { latex: math.slice(2, -2), display: true };
  if (math.startsWith("\\[")) return { latex: math.slice(2, -2), display: true };
  if (math.startsWith("\\(")) return { latex: math.slice(2, -2), display: false };
  if (math.startsWith("$")) return { latex: math.slice(1, -1), display: false };
  const open = /^\\begin\{([A-Za-z]+)\*?\}/.exec(math);
  const name = open?.[1] ?? "";
  let body = math.slice(open?.[0].length ?? 0, math.lastIndexOf("\\end{"));
  if (name === "alignat") body = body.replace(/^\s*\{\d+\}/, "");
  // Numbering commands mean nothing in a preview, and KaTeX refuses some of them.
  body = body.replace(/\\label\s*\{[^{}]*\}|\\nonumber\b|\\notag\b/g, "");
  const wrap = WRAP[name];
  return {
    latex: wrap ? `\\begin{${wrap}}${body}\\end{${wrap}}` : body,
    display: name !== "math",
  };
}

/** The math of `text` the cursor `pos` is in (after the opening delimiter's first character,
 *  before the end of the closing one), or null. */
export function mathAtCursor(text: string, pos: number): MathAtCursor | null {
  const range = mathRanges(text).find(([from, to]) => from < pos && pos < to);
  if (!range) return null;
  const [from, to] = range;
  return { from, to, ...bodyOf(text.slice(from, to)) };
}

/** The math at the main cursor of `state`, looked for in its paragraph only. */
function mathIn(state: EditorState): MathAtCursor | null {
  const { main } = state.selection;
  if (!main.empty) return null;
  const [start, end] = paragraphAround(state, main.head);
  const found = mathAtCursor(state.sliceDoc(start, end), main.head - start);
  return found && { ...found, from: found.from + start, to: found.to + start };
}

const hide = StateEffect.define<null>();

interface Preview {
  math: MathAtCursor | null;
  /** Where the math Esc hid starts; it stays hidden while the cursor is in it. */
  hidden: number | null;
  tooltip: Tooltip | null;
}

/** Where the box sits: above the math, or above the cursor's line in math over several lines,
 *  so it stays in view while a long environment is edited. */
function anchorOf(state: EditorState, math: MathAtCursor): number {
  return Math.max(math.from, state.doc.lineAt(state.selection.main.head).from);
}

export interface MathPreviewOptions {
  /** The button that turns the preview off (i18n). */
  off: string;
  /** The box's name for screen readers (i18n). */
  label: string;
  onOff: () => void;
}

/** The box: KaTeX's drawing, or KaTeX's message as plain text, and the off button. */
function render(math: MathAtCursor, options: MathPreviewOptions): HTMLElement {
  const dom = document.createElement("div");
  dom.className = "cm-math-preview";
  dom.setAttribute("role", "note");
  dom.setAttribute("aria-label", options.label);
  const body = document.createElement("div");
  body.className = "cm-math-preview-body";
  try {
    // KaTeX escapes its input.
    body.innerHTML = katex.renderToString(math.latex, { displayMode: math.display, throwOnError: true });
  } catch (e) {
    body.className = "cm-math-preview-error";
    body.textContent = e instanceof Error ? e.message : String(e);
  }
  const off = document.createElement("button");
  off.type = "button";
  off.className = "cm-math-preview-off";
  off.textContent = options.off;
  // Keep the editor's focus and cursor.
  off.addEventListener("mousedown", (e) => e.preventDefault());
  off.addEventListener("click", () => options.onOff());
  dom.append(body, off);
  return dom;
}

function previewField(options: MathPreviewOptions) {
  const tooltipOf = (
    state: EditorState,
    math: MathAtCursor | null,
    hidden: number | null,
    old: Preview | null,
  ): Tooltip | null => {
    if (!math || hidden === math.from) return null;
    const pos = anchorOf(state, math);
    const same =
      old?.math &&
      old.tooltip?.pos === pos &&
      old.math.latex === math.latex &&
      old.math.display === math.display;
    if (same) return old.tooltip;
    return { pos, above: true, create: () => ({ dom: render(math, options) }) };
  };
  return StateField.define<Preview>({
    create(state) {
      const math = mathIn(state);
      return { math, hidden: null, tooltip: tooltipOf(state, math, null, null) };
    },
    update(value, tr) {
      const asked = tr.effects.some((e) => e.is(hide));
      if (!asked && !tr.docChanged && !tr.selection) return value;
      const math = mathIn(tr.state);
      let hidden = value.hidden === null ? null : tr.changes.mapPos(value.hidden);
      if (asked && math) hidden = math.from;
      if (!math || hidden !== math.from) hidden = null;
      return { math, hidden, tooltip: tooltipOf(tr.state, math, hidden, value) };
    },
    provide: (field) => showTooltip.from(field, (value) => value.tooltip),
  });
}

/** The preview as an editor extension. */
export function mathPreview(options: MathPreviewOptions): Extension {
  const field = previewField(options);
  const escape = (view: EditorView) => {
    if (!view.state.field(field).tooltip) return false;
    view.dispatch({ effects: hide.of(null) });
    return true;
  };
  return [field, Prec.high(keymap.of([{ key: "Escape", run: escape }]))];
}
