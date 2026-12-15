import { useRef, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";

interface Props {
  label: string;
  value: number;
  min: number;
  max: number;
  /** How far one arrow key moves the value. */
  step: number;
  /** Pointer x → new value; the caller clamps it. */
  toValue: (clientX: number) => number;
  onChange: (value: number) => void;
  className?: string;
  children?: ReactNode;
}

/** A vertical separator the user drags with the pointer or moves with ← / →. A press that
 *  starts on a button inside it (the ⇄ on the divider) is left to that button. */
export function ResizeHandle({
  label,
  value,
  min,
  max,
  step,
  toValue,
  onChange,
  className,
  children,
}: Props) {
  const dragging = useRef(false);

  const down = (e: PointerEvent<HTMLDivElement>) => {
    if ((e.target as Element).closest("button")) return;
    e.preventDefault();
    dragging.current = true;
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    if (dragging.current) onChange(toValue(e.clientX));
  };
  const up = (e: PointerEvent<HTMLDivElement>) => {
    dragging.current = false;
    e.currentTarget.releasePointerCapture?.(e.pointerId);
  };
  const key = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      onChange(value + (e.key === "ArrowRight" ? step : -step));
    }
  };

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={Math.round(value)}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      className={className ? `resize ${className}` : "resize"}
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
