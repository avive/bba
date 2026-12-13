// A STAR RATING: one to five, or none at all, given by the person in a
// form gathered for a later submit (the feedback dialog first).
//
// Radix's toggle group, single, as the segmented control is: the group is a
// radio group, each star a radio carrying whether it is the chosen one, and
// the arrow keys walk the stars with Space or Enter choosing. UNLIKE A
// SEGMENTED CONTROL, PRESSING THE CHOSEN STAR AGAIN CLEARS IT, since giving
// no rating is a real answer. Every star up to the chosen one is filled, and
// up to the one under the pointer while it rests on the row, so the person
// sees what a press would give. The filled star is the accent: colour here
// says chosen, as the switch's on does.

import * as ToggleGroupPrimitive from "@radix-ui/react-toggle-group";
import { Star } from "lucide-react";
import { useState } from "react";
import { Tooltip, TooltipContent, TooltipTrigger } from "./tooltip";
import { cn } from "@/lib/utils";

const STARS = [1, 2, 3, 4, 5] as const;

export function StarRating({
  value,
  onValueChange,
  disabled = false,
  className,
  ...rest
}: {
  /** From 1 to 5, or null for no rating. */
  value: number | null;
  onValueChange: (value: number | null) => void;
  disabled?: boolean;
  className?: string;
  /** What is being rated, said to a screen reader: the words, or the id of
   *  the line on the page that says it. */
  "aria-label"?: string;
  "aria-labelledby"?: string;
}) {
  const [pointing, setPointing] = useState<number | null>(null);
  const shown = pointing ?? value ?? 0;
  return (
    <ToggleGroupPrimitive.Root
      data-slot="star-rating"
      type="single"
      value={value === null ? "" : String(value)}
      // The chosen star pressed again answers an empty value: no rating.
      onValueChange={(next) => onValueChange(next === "" ? null : Number(next))}
      disabled={disabled}
      onPointerLeave={() => setPointing(null)}
      className={cn("inline-flex shrink-0 items-center gap-0.5", className)}
      {...rest}
    >
      {STARS.map((star) => (
        // THE TOOLTIP HANGS ON A WRAPPER, NEVER ON THE STAR, as on a
        // segmented control: a tooltip trigger's `data-state` would replace
        // the star's "on".
        <Tooltip key={star}>
          <TooltipTrigger asChild>
            <span className="inline-flex">
              <ToggleGroupPrimitive.Item
                value={String(star)}
                aria-label={star === 1 ? "1 star" : `${star} stars`}
                onPointerEnter={() => {
                  if (!disabled) setPointing(star);
                }}
                className={cn(
                  "inline-flex size-8 cursor-pointer items-center justify-center p-0",
                  // `design/base.css` dresses every bare button with a border and
                  // a ground; a star states that it has neither.
                  "rounded-control border-0 bg-transparent outline-none",
                  "transition-[color,box-shadow] duration-150",
                  "focus-visible:ring-[3px] focus-visible:ring-ring",
                  "disabled:cursor-not-allowed disabled:opacity-50",
                  star <= shown ? "text-primary" : "text-faint",
                  "[&_svg]:pointer-events-none [&_svg]:size-5 [&_svg]:shrink-0",
                )}
              >
                <Star
                  aria-hidden="true"
                  className={cn(star <= shown && "fill-current")}
                />
              </ToggleGroupPrimitive.Item>
            </span>
          </TooltipTrigger>
          <TooltipContent>
            {star === 1 ? "Give 1 star" : `Give ${star} stars`}
          </TooltipContent>
        </Tooltip>
      ))}
    </ToggleGroupPrimitive.Root>
  );
}
