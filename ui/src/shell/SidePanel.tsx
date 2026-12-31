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
  onClose: () => void;
}

/** The panel at the left, lying over the panes, resized by dragging its right edge. It closes
 *  on Escape (that Escape goes no further, and focus goes back where it was) and on a press
 *  outside it and the top bar (whose buttons open and close it). */
export function SidePanel({ title, tools, width, onWidth, children, onClose }: Props) {
  const { t } = useTranslation();
  const box = useRef<HTMLElement>(null);

  // Focus moves in on opening, and back on Escape: typing goes where the panel was opened from.
  const before = useRef<Element | null>(null);
  useEffect(() => {
    before.current = document.activeElement;
    const panel = box.current;
    const field = panel?.querySelector<HTMLElement>(".side-body input");
    (field ?? panel)?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    const press = (e: PointerEvent) => {
      const target = e.target as Element | null;
      if (box.current?.contains(target) || target?.closest(".topbar")) return;
      onClose();
    };
    // Bubbling, so a menu or a field inside that handles Escape itself goes first. Stopped
    // here, so the app's own Escape (closing Settings or Add paper) waits for the next one.
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      e.stopPropagation();
      const back = before.current;
      onClose();
      if (back instanceof HTMLElement && back.isConnected) back.focus({ preventScroll: true });
    };
    document.addEventListener("pointerdown", press);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("pointerdown", press);
      document.removeEventListener("keydown", key);
    };
  }, [onClose]);

  return (
    <aside className="side overlay" style={{ width }} aria-label={title} ref={box} tabIndex={-1}>
      <div className="side-head">
        <span className="side-title">{title}</span>
        <span className="grow" />
        {tools}
      </div>
      <div className="side-body">{children}</div>
      <ResizeHandle
        className="side-edge"
        label={t("shell.resizePanel")}
        value={width}
        min={PANEL_MIN}
        max={PANEL_MAX}
        step={10}
        // The panel starts at the window's left edge.
        toValue={(x) => clampPanelWidth(x)}
        onChange={(px) => onWidth(clampPanelWidth(px))}
      />
    </aside>
  );
}
