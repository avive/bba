// A SEGMENTED CONTROL: one choice out of a few, all of them in sight, the
// chosen one raised, the way a pro settings screen offers a theme: system,
// light and dark as three marks in one strip.
//
// Radix's toggle group, single: the group is a radio group, each segment a
// radio carrying whether it is chosen, and the arrow keys walk them. A
// segment cannot be un-chosen by pressing it again, since one of them is
// always the setting. A segment that shows only a mark carries its name as
// its label and says what it is in a tooltip, its `hint`.

import * as ToggleGroupPrimitive from "@radix-ui/react-toggle-group";
import type { ComponentProps, ReactNode } from "react";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

export function SegmentedControl({
  value,
  onValueChange,
  className,
  children,
  ...rest
}: {
  value: string;
  onValueChange: (value: string) => void;
  className?: string;
  children: ReactNode;
  "aria-label": string;
}) {
  return (
    <ToggleGroupPrimitive.Root
      data-slot="segmented-control"
      type="single"
      value={value}
      // Pressing the chosen segment again answers an empty value, which
      // would leave the setting with none.
      onValueChange={(next) => {
        if (next !== "") onValueChange(next);
      }}
      className={cn(
        "inline-flex shrink-0 items-center gap-0.5 rounded-control bg-accent p-0.5",
        className,
      )}
      {...rest}
    >
      {children}
    </ToggleGroupPrimitive.Root>
  );
}

export function SegmentedControlItem({
  hint,
  ...rest
}: ComponentProps<typeof ToggleGroupPrimitive.Item> & {
  /** What the segment is, said on a hover or a focus: every option shows
   *  a tooltip. */
  hint?: string;
}) {
  if (!hint) return <TheSegment {...rest} />;
  // THE TOOLTIP HANGS ON A WRAPPER, NEVER ON THE SEGMENT, as it does on a
  // tab: a tooltip trigger's `data-state` would replace the segment's
  // "on" and the chosen one would lose its look.
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="inline-flex">
          <TheSegment {...rest} />
        </span>
      </TooltipTrigger>
      <TooltipContent>{hint}</TooltipContent>
    </Tooltip>
  );
}

function TheSegment({
  className,
  ...rest
}: ComponentProps<typeof ToggleGroupPrimitive.Item>) {
  return (
    <ToggleGroupPrimitive.Item
      data-slot="segmented-control-item"
      className={cn(
        "inline-flex h-7 min-w-8 cursor-pointer items-center justify-center gap-1.5 px-2",
        "rounded-control border-0 bg-transparent text-small text-muted-foreground outline-none",
        "transition-[background-color,color,box-shadow] duration-150",
        "hover:text-foreground",
        "data-[state=on]:bg-card data-[state=on]:text-foreground data-[state=on]:shadow-rest",
        "focus-visible:ring-[3px] focus-visible:ring-ring",
        "[&_svg]:pointer-events-none [&_svg]:size-4 [&_svg]:shrink-0",
        className,
      )}
      {...rest}
    />
  );
}
