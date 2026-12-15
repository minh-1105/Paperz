import { useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { readerColumns } from "../Reader";
import { ResizeHandle } from "../shell/ResizeHandle";
import { SPLIT_MAX, SPLIT_MIN, clampSplit, type Layout } from "../shell/layout";

interface Props {
  layout: Layout;
  /** Width of the left pane in percent. */
  split: number;
  onSplit: (pct: number) => void;
  left: ReactNode;
  right: ReactNode;
}

/** Write mode's two panes (source, PDF) with a divider to drag or move with ← / →. */
export function WritePanes({ layout, split, onSplit, left, right }: Props) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const toPct = (clientX: number) => {
    const rect = box.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return split;
    return clampSplit(((clientX - rect.left) / rect.width) * 100);
  };
  return (
    <div
      className="write-panes"
      ref={box}
      style={{ gridTemplateColumns: readerColumns(layout, split) }}
    >
      <div className={layout === "right" ? "pane hidden" : "pane"}>{left}</div>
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
        />
      ) : (
        <div className="pane-divider" aria-hidden />
      )}
      <div className={layout === "left" ? "pane hidden" : "pane"}>{right}</div>
    </div>
  );
}
