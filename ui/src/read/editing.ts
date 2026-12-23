import type { HumanSave, PlaceholderIssue, SectionView } from "../api/generated";

/** A unit whose translation is open in the editor, and how its last save went. */
export interface EditTarget {
  docId: string;
  sectionId: string;
  blockId: string;
  /** The text it is translated from, for the placeholders it needs. */
  source: string;
  initial: string;
  /** The current human translation the user chose to replace, else null. */
  replaces: string | null;
  /** The set-aside translation this text comes from, else null. */
  fromSetAside: number | null;
  /** Placeholder problems from the last refused save. */
  issues: PlaceholderIssue[];
  saving: boolean;
  /** Set after a `kept_human` answer: the human text now stored. */
  conflict: string | null;
  /** A failed save, as a message or code. */
  error: string | null;
}

/** The words of a label of a figure or a table by its ID, with the block's translations of its labels. */
function labelOf(view: SectionView, id: string) {
  for (const { block, labels } of view.blocks) {
    if (block.type !== "figure" && block.type !== "table") continue;
    const label = block.labels?.find((l) => l.id === id);
    if (label) return { text: label.text, view: labels?.find((l) => l.id === id) };
  }
  return null;
}

/** The text a unit is translated from: a titled heading, a paragraph, a caption or the
 *  words of a figure label.
 *  Null for equations, code, figures and tables without a caption, and unknown IDs. */
export function sourceOf(view: SectionView, blockId: string): string | null {
  if (blockId === `${view.section_id}.h`) return view.heading.trim() !== "" ? view.heading : null;
  const block = view.blocks.find((b) => b.block.id === blockId)?.block;
  switch (block?.type) {
    case "paragraph":
      return block.text;
    case "figure":
    case "table":
      return block.caption ?? null;
    case undefined:
      return labelOf(view, blockId)?.text ?? null;
    default:
      return null;
  }
}

export function startEdit(view: SectionView, blockId: string): EditTarget | null {
  const source = sourceOf(view, blockId);
  if (source === null) return null;
  const translation =
    blockId === `${view.section_id}.h`
      ? view.heading_translation
      : (view.blocks.find((b) => b.block.id === blockId) ?? labelOf(view, blockId)?.view)
          ?.translation;
  return {
    docId: view.doc_id,
    sectionId: view.section_id,
    blockId,
    source,
    initial: translation?.text ?? "",
    replaces: translation?.origin === "human" ? translation.text : null,
    fromSetAside: null,
    issues: [],
    saving: false,
    conflict: null,
    error: null,
  };
}

/** The editor after a save answered: closed (null) when saved, else open with the reason. */
export function applySave(target: EditTarget, result: HumanSave): EditTarget | null {
  const open = { ...target, saving: false, issues: [], conflict: null, error: null };
  switch (result.outcome) {
    case "saved":
      return null;
    case "kept_human":
      return { ...open, conflict: result.current };
    case "rejected":
      return { ...open, issues: result.issues };
    case "empty":
      return open;
  }
}
