// A RESIZE HANDLE: the border between two panes, which the person drags to
// set how wide the pane before it is.
//
// It is a real control, not a strip that only a mouse can use: it takes
// the focus, the arrow keys move it a step at a time, Home and End take it
// to either end, and a screen reader hears it as a separator with a value,
// which is ARIA's own shape for a splitter. The caller keeps the width and
// says what the ends are; the handle reads the pointer against the left
// edge of the pane before it, so it needs no measure of its own.
//
// IT DOES NOT SHOW UNTIL IT IS REACHED FOR: no thin line stands between
// the two panes at rest. The panes have edges of their own against the
// wallpaper, and a rule drawn between them reads as a scratch across the
// picture. It keeps its full width and its cursor, so the drag is exactly
// as catchable, and paints itself under the pointer or with the focus.

import { type KeyboardEvent, useState } from "react";
import { cn } from "@/lib/utils";

export function ResizeHandle({
  label,
  value,
  min,
  max,
  step = 24,
  onResize,
  onResizeEnd,
  className,
}: {
  /** What dragging it does, to a screen reader. */
  label: string;
  /** How wide the pane before it is now, in pixels. */
  value: number;
  min: number;
  max: number;
  /** How far one arrow key moves it. */
  step?: number;
  /** The width the person is asking for; the caller holds it to its ends. */
  onResize: (width: number) => void;
  /** The drag or the key is over, which is when a width is worth keeping. */
  onResizeEnd?: (() => void) | undefined;
  className?: string | undefined;
}) {
  const [dragging, setDragging] = useState(false);

  const keyed = (event: KeyboardEvent<HTMLDivElement>) => {
    const to =
      event.key === "ArrowLeft"
        ? value - step
        : event.key === "ArrowRight"
          ? value + step
          : event.key === "Home"
            ? min
            : event.key === "End"
              ? max
              : null;
    if (to === null) return;
    event.preventDefault();
    onResize(Math.min(Math.max(to, min), max));
    onResizeEnd?.();
  };

  return (
    <div
      data-slot="resize-handle"
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={Math.round(value)}
      aria-valuemin={Math.round(min)}
      aria-valuemax={Math.round(max)}
      tabIndex={0}
      data-dragging={dragging || undefined}
      onKeyDown={keyed}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        setDragging(true);
      }}
      onPointerMove={(event) => {
        if (!dragging) return;
        const before = event.currentTarget.previousElementSibling;
        const left = before?.getBoundingClientRect().left ?? 0;
        onResize(event.clientX - left);
      }}
      onPointerUp={(event) => {
        event.currentTarget.releasePointerCapture(event.pointerId);
        setDragging(false);
        onResizeEnd?.();
      }}
      className={cn(
        // Wider than it looks, so it is catchable, and overlapping the
        // panes on both sides by the same amount so it takes no room.
        "flex-none w-[7px] -mx-[3px] cursor-col-resize touch-none outline-none",
        "border-x-[3px] border-transparent bg-transparent bg-clip-content",
        "transition-colors duration-(--settle)",
        "hover:bg-muted-foreground data-[dragging]:bg-muted-foreground",
        "focus-visible:bg-ring",
        className,
      )}
    />
  );
}
