import { useEffect, type RefObject } from "react";

/** Closes a popup menu on a press outside `area` and on Escape. Escape is caught before
 *  anything else hears it, so one press closes only the menu. */
export function useDismiss(area: RefObject<HTMLElement | null>, onClose: () => void): void {
  useEffect(() => {
    const press = (e: PointerEvent) => {
      if (area.current && !area.current.contains(e.target as Node)) onClose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    document.addEventListener("pointerdown", press);
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("pointerdown", press);
      document.removeEventListener("keydown", key, true);
    };
  }, [area, onClose]);
}
