import { useRef, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";

interface Props {
  label: string;
  value: number;
  min: number;
  max: number;
  /** How far one arrow key moves the value. */
  step: number;
  /** The handle's own direction: "vertical" (default) sits between columns, "horizontal"
   *  between rows. */
  orientation?: "vertical" | "horizontal";
  /** Pointer coordinate along the handle's axis of movement (x for a vertical handle, y for
   *  a horizontal one) → new value; the caller clamps it. */
  toValue: (client: number) => number;
  onChange: (value: number) => void;
  className?: string;
  children?: ReactNode;
}

/** A separator the user drags with the pointer or moves with ← / → (↑ / ↓ when
 *  horizontal). A press that
 *  starts on a button inside it (the ⇄ on the divider) is left to that button. */
export function ResizeHandle({
  label,
  value,
  min,
  max,
  step,
  orientation = "vertical",
  toValue,
  onChange,
  className,
  children,
}: Props) {
  const dragging = useRef(false);
  const horizontal = orientation === "horizontal";

  const down = (e: PointerEvent<HTMLDivElement>) => {
    if ((e.target as Element).closest("button")) return;
    e.preventDefault();
    dragging.current = true;
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    if (dragging.current) onChange(toValue(horizontal ? e.clientY : e.clientX));
  };
  const up = (e: PointerEvent<HTMLDivElement>) => {
    dragging.current = false;
    e.currentTarget.releasePointerCapture?.(e.pointerId);
  };
  const key = (e: KeyboardEvent<HTMLDivElement>) => {
    const [back, forward] = horizontal ? ["ArrowUp", "ArrowDown"] : ["ArrowLeft", "ArrowRight"];
    if (e.key === back || e.key === forward) {
      e.preventDefault();
      onChange(value + (e.key === forward ? step : -step));
    }
  };

  return (
    <div
      role="separator"
      aria-orientation={orientation}
      aria-label={label}
      aria-valuenow={Math.round(value)}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      className={["resize", horizontal && "horizontal", className].filter(Boolean).join(" ")}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      onKeyDown={key}
    >
      {children}
    </div>
  );
}
