import type { Block, LabelMode, LabelView, SectionView } from "../api/generated";

type Label = NonNullable<Extract<Block, { type: "figure" | "table" }>["labels"]>[number];

export const LABEL_MODES: LabelMode[] = ["place", "key_only", "keep"];

const key = (docId: string) => `paperz.labelMode.${docId}`;

/** What to do with the words inside this paper's figures in a translated PDF, as chosen
 *  last; in the figure if nothing (or an unknown value) is stored. */
export function savedLabelMode(docId: string): LabelMode {
  try {
    const stored = localStorage.getItem(key(docId));
    return LABEL_MODES.find((m) => m === stored) ?? "place";
  } catch {
    return "place";
  }
}

export function saveLabelMode(docId: string, mode: LabelMode): void {
  try {
    localStorage.setItem(key(docId), mode);
  } catch {
    // Storage may be off; the choice then lasts for this project only.
  }
}

/** Whether you chose to keep a label's original words (`core::labels::is_kept`). */
export function keptByYou(label: Label, shown: LabelView): boolean {
  return (
    shown.translation?.origin === "human" && shown.translation.text.trim() === label.text.trim()
  );
}

/** Whether a caption can hold the key of a figure's labels (`core::labels::key_captions`):
 *  its own, or the next one in the same run of figures. */
function hasKey(view: SectionView, blockId: string): boolean {
  const from = view.blocks.findIndex((b) => b.block.id === blockId);
  for (const { block } of from < 0 ? [] : view.blocks.slice(from)) {
    if (block.type !== "figure") return false;
    if (block.caption != null) return true;
  }
  return false;
}

/** Where a label's translation goes under the paper's `mode`; null without a translation. */
export function placementIn(
  mode: LabelMode,
  view: SectionView,
  blockId: string,
  shown: LabelView,
): LabelView["placement"] {
  if (!shown.placement || shown.placement === "kept" || mode === "place")
    return shown.placement ?? null;
  // "Only in the key" is about figures: a table's words stay in its cells.
  const table = view.blocks.some((b) => b.block.id === blockId && b.block.type === "table");
  if (table && mode === "key_only") return shown.placement ?? null;
  return mode === "key_only" && hasKey(view, blockId) ? "key" : "kept";
}
