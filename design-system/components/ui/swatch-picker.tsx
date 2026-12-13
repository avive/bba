// A SWATCH PICKER: one look out of several, every one in sight as a small
// sample of itself, the chosen one ringed. A colour is a round DOT of it;
// a pattern is a TILE drawing it. It is the segmented control's behaviour
// with samples for marks, and too many of them to sit in one strip, so the
// samples wrap.
//
// Radix's toggle group, single: the group is a radio group, each swatch a
// radio carrying whether it is chosen, and the arrow keys walk them. A
// swatch cannot be un-chosen by pressing it again, since one of them is
// always the setting. A swatch shows only its sample, so it carries the
// sample's name as its label and says it in a tooltip, its `hint`.

import * as ToggleGroupPrimitive from "@radix-ui/react-toggle-group";
import type { ComponentProps, ReactNode } from "react";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

export function SwatchPicker({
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
      data-slot="swatch-picker"
      type="single"
      value={value}
      // Pressing the chosen swatch again answers an empty value, which
      // would leave the setting with none.
      onValueChange={(next) => {
        if (next !== "") onValueChange(next);
      }}
      className={cn("flex max-w-72 flex-wrap gap-2", className)}
      {...rest}
    >
      {children}
    </ToggleGroupPrimitive.Root>
  );
}

type SwatchProps = ComponentProps<typeof ToggleGroupPrimitive.Item> &
  ({ shape: "dot"; colour: string } | { shape: "tile"; colour?: undefined });

/** One swatch. A `dot` is filled with `colour`, which names a token,
 *  `var(--hue-teal)` say, and never a value of its own; a `tile` holds a
 *  drawing as its children. */
export function SwatchPickerItem({
  hint,
  ...rest
}: SwatchProps & {
  /** The swatch's name, said on a hover or a focus: every option shows a
   *  tooltip. */
  hint?: string;
}) {
  if (!hint) return <TheSwatch {...rest} />;
  // THE TOOLTIP HANGS ON A WRAPPER, NEVER ON THE SWATCH, as it does on a
  // tab: a tooltip trigger's `data-state` would replace the swatch's "on"
  // and the chosen one would lose its ring.
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="inline-flex">
          <TheSwatch {...rest} />
        </span>
      </TooltipTrigger>
      <TooltipContent>{hint}</TooltipContent>
    </Tooltip>
  );
}

function TheSwatch({
  shape,
  colour,
  className,
  style,
  children,
  ...rest
}: SwatchProps) {
  return (
    <ToggleGroupPrimitive.Item
      data-slot="swatch-picker-item"
      className={cn(
        "shrink-0 cursor-pointer overflow-hidden border-0 p-0 outline-none",
        shape === "dot" ? "size-6 rounded-full" : "h-10 w-16 rounded-control",
        "shadow-[inset_0_0_0_1px_var(--hairline)]",
        "transition-[box-shadow] duration-150",
        "data-[state=on]:shadow-[0_0_0_2px_var(--background),0_0_0_4px_var(--foreground)]",
        "focus-visible:ring-[3px] focus-visible:ring-ring",
        className,
      )}
      style={colour ? { ...style, backgroundColor: colour } : style}
      {...rest}
    >
      {children}
    </ToggleGroupPrimitive.Item>
  );
}
