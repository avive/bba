// THE THINKING LEVELS A MODEL TAKES, as colour-filled pills from yellow to
// red rather than a sentence listing them. The lowest level is
// the palette's yellow, the highest its red, and each level between is the
// two mixed by its place in the list, so a model with two levels and one
// with six both end on red.
//
// The pill keeps a badge's shape and type. Its colour says how hard the
// model thinks, which is the one place a pill's colour is not a state.

import type { CSSProperties } from "react";
import { cn } from "@/lib/utils";

/** A level's fill: yellow at the first, red at the last. */
function theFillAt(place: number, count: number): CSSProperties {
  const towardRed = count < 2 ? 0 : Math.round((place / (count - 1)) * 100);
  return {
    backgroundColor: `color-mix(in srgb, var(--hue-red) ${towardRed}%, var(--hue-yellow))`,
    // Dark words on the yellow half, white on the red half.
    color: towardRed > 60 ? "var(--primary-foreground)" : "var(--hue-graphite)",
  };
}

export function ThinkingLevels({
  levels,
  label,
  className,
}: {
  /** The levels, lowest first, as the model lists them. */
  levels: readonly string[];
  /** A level's name in words. */
  label: (level: string) => string;
  className?: string;
}) {
  return (
    <span
      data-slot="thinking-levels"
      className={cn("flex flex-wrap items-center gap-1", className)}
    >
      {levels.map((level, place) => (
        <span
          key={level}
          className="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-tiny font-semibold leading-tight uppercase tracking-wide whitespace-nowrap"
          style={theFillAt(place, levels.length)}
        >
          {label(level)}
        </span>
      ))}
    </span>
  );
}
