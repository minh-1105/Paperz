import katex from "katex";
import type { ReactNode } from "react";
import type { SectionView } from "./api/generated";

const TOKEN = /⟦([A-Z]+\d+)⟧/g;

export type Piece =
  | { kind: "text"; text: string }
  | { kind: "math"; latex: string }
  | { kind: "label"; text: string };

/** Splits text with `⟦…⟧` placeholders into plain text, inline math and labels. */
export function splitPlaceholders(
  text: string,
  view: Pick<SectionView, "placeholders" | "placeholder_text">,
): Piece[] {
  const pieces: Piece[] = [];
  let last = 0;
  for (const match of text.matchAll(TOKEN)) {
    const id = match[1] ?? "";
    if (match.index > last) pieces.push({ kind: "text", text: text.slice(last, match.index) });
    const placeholder = view.placeholders[id];
    const label = view.placeholder_text[id];
    if (placeholder?.kind === "math_inline") {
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

export function RichText({
  text,
  view,
}: {
  text: string;
  view: Pick<SectionView, "placeholders" | "placeholder_text">;
}): ReactNode {
  return splitPlaceholders(text, view).map((piece, i) => {
    switch (piece.kind) {
      case "text":
        return <span key={i}>{piece.text}</span>;
      case "math":
        return <Formula key={i} latex={piece.latex} />;
      case "label":
        return (
          <span key={i} className="label">
            {piece.text}
          </span>
        );
    }
  });
}
