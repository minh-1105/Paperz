// Translation text with `⟦…⟧` placeholders ⇄ the editor's one-paragraph document, where each
// placeholder is an atom. Pure: no TipTap import, so it is tested on its own.

/**
 * A well-formed token, as `core::placeholder` writes it: M, C, R, U, K or F and a number from
 * 1; a formatting pair's closing mark has a `/` before its ID (`⟦/F1⟧`).
 */
const TOKEN = /⟦(\/F[1-9][0-9]*|[MCRUKF][1-9][0-9]*)⟧/g;

export type EditorInline =
  | { type: "text"; text: string }
  | { type: "placeholder"; attrs: { id: string } };

export interface EditorDoc {
  type: "doc";
  content: [{ type: "paragraph"; content?: EditorInline[] }];
}

export function toEditorDoc(text: string): EditorDoc {
  const content: EditorInline[] = [];
  let last = 0;
  for (const match of text.matchAll(TOKEN)) {
    if (match.index > last) content.push({ type: "text", text: text.slice(last, match.index) });
    content.push({ type: "placeholder", attrs: { id: match[1] ?? "" } });
    last = match.index + match[0].length;
  }
  if (last < text.length) content.push({ type: "text", text: text.slice(last) });
  return {
    type: "doc",
    content: [content.length ? { type: "paragraph", content } : { type: "paragraph" }],
  };
}

export function fromEditorDoc(doc: EditorDoc): string {
  return doc.content
    .map((paragraph) =>
      (paragraph.content ?? [])
        .map((node) => (node.type === "text" ? node.text : `⟦${node.attrs.id}⟧`))
        .join(""),
    )
    .join("\n");
}

/** The placeholder IDs in `text`, in order, with repeats. */
export function placeholderIds(text: string): string[] {
  return [...text.matchAll(TOKEN)].map((m) => m[1] ?? "");
}

/** The source's placeholders the translation has fewer copies of, in source order. */
export function missingIds(source: string, text: string): string[] {
  const have = new Map<string, number>();
  for (const id of placeholderIds(text)) have.set(id, (have.get(id) ?? 0) + 1);
  const missing: string[] = [];
  for (const id of placeholderIds(source)) {
    const n = have.get(id) ?? 0;
    if (n > 0) have.set(id, n - 1);
    else missing.push(id);
  }
  return missing;
}
