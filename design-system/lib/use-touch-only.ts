import { useEffect, useState } from "react";

const TOUCHED = "(hover: none) and (pointer: coarse)";

/** Whether the screen is touched rather than pointed at: a phone or a
 * tablet. It follows the media query, so it changes when the device
 * does. */
export function useTouchOnly(): boolean {
  const [touch, setTouch] = useState(
    () =>
      typeof window !== "undefined" &&
      (window.matchMedia?.(TOUCHED).matches ?? false),
  );
  useEffect(() => {
    const list = window.matchMedia?.(TOUCHED);
    if (!list) return;
    const changed = () => setTouch(list.matches);
    list.addEventListener("change", changed);
    return () => list.removeEventListener("change", changed);
  }, []);
  return touch;
}
