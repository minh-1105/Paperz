import { useEffect, useState } from "react";

/** The window's width in CSS pixels (fewer when the interface is zoomed), kept up to date. */
export function useAppWidth(): number {
  const [width, setWidth] = useState(() => window.innerWidth);
  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  return width;
}
