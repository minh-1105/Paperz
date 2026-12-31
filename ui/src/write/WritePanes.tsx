import { useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { readerColumns } from "../Reader";
import { Icon } from "../shell/icons";
import { ResizeHandle } from "../shell/ResizeHandle";
import { SPLIT_MAX, SPLIT_MIN, clampSplit, type Layout } from "../shell/layout";
import { ToolbarHostContext } from "./toolbarHost";

interface Props {
  layout: Layout;
  /** Width of the left pane in percent. */
  split: number;
  onSplit: (pct: number) => void;
  left: ReactNode;
  right: ReactNode;
  /** SyncTeX jumps, as two arrows on the divider; left out when `synctex` is missing. */
  sync?: { toPdf: () => void; toSource: () => void };
  /** What the toolbar above the editor starts with (the open file). */
  lead?: ReactNode;
}

/** The PDF pane never gets narrower than this when both show: room for the two headers of
 *  the side-by-side view and for its notices. */
const PDF_PANE_MIN = 280;

/** Nor the editor pane, which then holds the PDF toolbar: room for its controls that never
 *  fold, and the more button. */
const EDITOR_PANE_MIN = 280;

/** Write mode's two panes (source, PDF) with a divider to drag or move with ← / →. */
export function WritePanes({ layout, split, onSplit, left, right, sync, lead }: Props) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  // The PDF pane's toolbar goes above the editor while both show, giving the PDF the row. With
  // only the editor it stays in the hidden PDF pane, with the log and notices it opens there.
  const [host, setHost] = useState<HTMLDivElement | null>(null);
  const editorShown = layout !== "right";
  const hosted = layout === "both";
  const toPct = (clientX: number) => {
    const rect = box.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return split;
    return clampSplit(((clientX - rect.left) / rect.width) * 100);
  };
  return (
    <div
      className="write-panes"
      ref={box}
      style={{ gridTemplateColumns: readerColumns(layout, split, 28, PDF_PANE_MIN, EDITOR_PANE_MIN) }}
    >
      <div className={editorShown ? "pane" : "pane hidden"}>
        {hosted && <div className="pane-toolbar" ref={setHost} />}
        {left}
      </div>
      {layout === "both" ? (
        <ResizeHandle
          className="pane-divider"
          label={t("shell.resizePanes")}
          value={split}
          min={SPLIT_MIN}
          max={SPLIT_MAX}
          step={2}
          toValue={toPct}
          onChange={(pct) => onSplit(clampSplit(pct))}
        >
          {sync && (
            <div className="sync-arrows">
              <button
                type="button"
                className="swap"
                aria-label={t("write.toPdf")}
                title={t("write.toPdf")}
                onClick={sync.toPdf}
              >
                <Icon name="toRight" size={14} />
              </button>
              <button
                type="button"
                className="swap"
                aria-label={t("write.toSource")}
                title={t("write.toSource")}
                onClick={sync.toSource}
              >
                <Icon name="toLeft" size={14} />
              </button>
            </div>
          )}
        </ResizeHandle>
      ) : (
        <div className="pane-divider" aria-hidden />
      )}
      <div className={layout === "left" ? "pane hidden" : "pane"}>
        <ToolbarHostContext.Provider value={hosted && host ? { el: host, lead } : null}>{right}</ToolbarHostContext.Provider>
      </div>
    </div>
  );
}
