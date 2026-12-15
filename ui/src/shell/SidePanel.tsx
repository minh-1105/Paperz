import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { PANEL_MAX, PANEL_MIN, clampPanelWidth } from "./layout";
import { ResizeHandle } from "./ResizeHandle";

interface Props {
  title: string;
  /** Buttons at the right of the panel's head. */
  tools?: ReactNode;
  width: number;
  onWidth: (px: number) => void;
  children: ReactNode;
}

/** The panel beside the rail, resized by dragging its right edge. */
export function SidePanel({ title, tools, width, onWidth, children }: Props) {
  const { t } = useTranslation();
  return (
    <>
      <aside className="side" style={{ width }} aria-label={title}>
        <div className="side-head">
          <span className="side-title">{title}</span>
          <span className="grow" />
          {tools}
        </div>
        <div className="side-body">{children}</div>
      </aside>
      <ResizeHandle
        className="side-edge"
        label={t("shell.resizePanel")}
        value={width}
        min={PANEL_MIN}
        max={PANEL_MAX}
        step={10}
        toValue={(x) => {
          // The panel starts right after the 48 px rail.
          return clampPanelWidth(x - 48);
        }}
        onChange={(px) => onWidth(clampPanelWidth(px))}
      />
    </>
  );
}
