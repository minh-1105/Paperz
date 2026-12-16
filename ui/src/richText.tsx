import katex from "katex";
import type { ReactNode } from "react";
import type { SectionView } from "./api/generated";

/** A token: `⟦M1⟧`, or a formatting mark `⟦F1⟧` / `⟦/F1⟧`. */
const TOKEN = /⟦(\/?)([A-Z]+\d+)⟧/g;

export type FormatStyle = "bold" | "italic" | "underline";

export type Piece =
  | { kind: "text"; text: string }
  | { kind: "math"; latex: string }
  | { kind: "label"; text: string }
  | { kind: "format"; style: FormatStyle; closing: boolean };

type Placeholders = Pick<SectionView, "placeholders" | "placeholder_text">;

function formatStyle(value: string): FormatStyle {
  return value === "bold" || value === "underline" ? value : "italic";
}

/** The style of a formatting pair's ID, or `undefined` if `id` is not one. */
export function formatOf(id: string, view: Placeholders): FormatStyle | undefined {
  const placeholder = view.placeholders[id.replace(/^\//, "")];
  return placeholder?.kind === "format" ? formatStyle(placeholder.value) : undefined;
}

/** How a formatting mark shows on its own (in the editor, in a list of issues): `⟨B`, `B⟩`. */
export function formatMarkLabel(id: string, style: FormatStyle): string {
  const letter = { bold: "B", italic: "I", underline: "U" }[style];
  return id.startsWith("/") ? `${letter}⟩` : `⟨${letter}`;
}

/** Splits text with `⟦…⟧` placeholders into plain text, inline math, labels and formatting marks. */
export function splitPlaceholders(text: string, view: Placeholders): Piece[] {
  const pieces: Piece[] = [];
  let last = 0;
  for (const match of text.matchAll(TOKEN)) {
    const closing = match[1] === "/";
    const id = match[2] ?? "";
    if (match.index > last) pieces.push({ kind: "text", text: text.slice(last, match.index) });
    const placeholder = view.placeholders[id];
    const label = view.placeholder_text[id];
    if (placeholder?.kind === "format") {
      pieces.push({ kind: "format", style: formatStyle(placeholder.value), closing });
    } else if (closing) {
      pieces.push({ kind: "text", text: match[0] });
    } else if (placeholder?.kind === "math_inline") {
      pieces.push({ kind: "math", latex: placeholder.value });
    } else if (label !== undefined) {
      pieces.push({ kind: "label", text: label });
    } else {
      // Unknown ID: show the token itself rather than hide it.
      pieces.push({ kind: "text", text: match[0] });
    }
    last = match.index + match[0].length;
  }
  if (last < text.length) pieces.push({ kind: "text", text: text.slice(last) });
  return pieces;
}

export function Formula({ latex, display = false }: { latex: string; display?: boolean }) {
  // KaTeX escapes its input; with throwOnError off a bad formula shows as red source text,
  // which the stylesheet turns black.
  const html = katex.renderToString(latex, { displayMode: display, throwOnError: false });
  return <span className={display ? "math display" : "math"} dangerouslySetInnerHTML={{ __html: html }} />;
}

const TAG = { bold: "strong", italic: "em", underline: "u" } as const;

interface Styled {
  style: FormatStyle | null;
  children: ReactNode[];
}

export function RichText({ text, view }: { text: string; view: Placeholders }): ReactNode {
  // Formatting marks open and close elements; a stray closing mark is ignored and a pair
  // left open ends with the text.
  const root: Styled = { style: null, children: [] };
  const stack: Styled[] = [root];
  const top = () => stack[stack.length - 1] ?? root;
  const close = () => {
    const done = stack.pop();
    if (!done?.style) return;
    const Tag = TAG[done.style];
    top().children.push(<Tag key={top().children.length}>{done.children}</Tag>);
  };
  splitPlaceholders(text, view).forEach((piece, i) => {
    const children = top().children;
    switch (piece.kind) {
      case "text":
        children.push(<span key={i}>{piece.text}</span>);
        break;
      case "math":
        children.push(<Formula key={i} latex={piece.latex} />);
        break;
      case "label":
        children.push(
          <span key={i} className="label">
            {piece.text}
          </span>,
        );
        break;
      case "format":
        if (!piece.closing) stack.push({ style: piece.style, children: [] });
        else if (top().style === piece.style && stack.length > 1) close();
        break;
    }
  });
  while (stack.length > 1) close();
  return root.children;
}

/** One placeholder on its own, e.g. in a list of issues: a formatting mark as `⟨B`. */
export function PlaceholderChip({ id, view }: { id: string; view: Placeholders }): ReactNode {
  const style = formatOf(id, view);
  if (style) return <span className="label">{formatMarkLabel(id, style)}</span>;
  return <RichText text={`⟦${id}⟧`} view={view} />;
}
