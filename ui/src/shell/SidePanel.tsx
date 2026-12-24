import { useEffect, useRef, type ReactNode } from "react";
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
  /** Lies over the panes instead of pushing them (a narrower window): it closes on Escape
   *  and on a press outside it, the rail and the top bar (their buttons open and close it). */
  overlay?: boolean;
  onClose?: () => void;
}

/** The panel beside the rail, resized by dragging its right edge. */
export function SidePanel({ title, tools, width, onWidth, children, overlay, onClose }: Props) {
  const { t } = useTranslation();
  const box = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!overlay || !onClose) return;
    const press = (e: PointerEvent) => {
      const target = e.target as Element | null;
      if (box.current?.contains(target) || target?.closest(".rail, .topbar")) return;
      onClose();
    };
    // Bubbling, so a menu or a field inside that handles Escape itself goes first.
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("pointerdown", press);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("pointerdown", press);
      document.removeEventListener("keydown", key);
    };
  }, [overlay, onClose]);
  if (overlay) {
    return (
      <aside className="side overlay" style={{ width }} aria-label={title} ref={box}>
        <div className="side-head">
          <span className="side-title">{title}</span>
          <span className="grow" />
          {tools}
        </div>
        <div className="side-body">{children}</div>
      </aside>
    );
  }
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
