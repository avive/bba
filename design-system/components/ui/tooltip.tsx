// A TOOLTIP. shadcn's, on Radix, wearing the design system's tokens.
//
// It exists so a card can say less, and what a card stops showing is
// reachable rather than gone: a task's last words or an item's
// description are shown when the pointer rests on the name.
//
// Radix's own is what makes that safe rather than a hover handler of our
// own: it opens on focus as well as on hover, so the keyboard reaches it;
// it closes on Escape; it stays inside the viewport at the edge of a
// column; and it is described to a screen reader as the name's own
// description rather than as a second thing to read.
//
// THE PROVIDER IS INSIDE, one per tooltip, so no screen has to remember
// to wrap itself in one. Radix's provider only shares the open and close
// delays between tooltips; a card that carries its own gets the same
// behaviour with nothing owed at the root of the app.

import * as Hint from "@radix-ui/react-tooltip";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export function Tooltip({
  delayDuration = 250,
  ...rest
}: ComponentProps<typeof Hint.Root>) {
  return (
    <Hint.Provider delayDuration={delayDuration}>
      <Hint.Root data-slot="tooltip" delayDuration={delayDuration} {...rest} />
    </Hint.Provider>
  );
}

/* eslint-disable-next-line react-refresh/only-export-components -- the
   re-exported Radix trigger IS a component; the rule cannot see through
   the alias, as in `dropdown-menu.tsx`. */
export const TooltipTrigger = Hint.Trigger;

/**
 * A TITLE AND WHAT IT HOLDS, on a hover or a focus, since every title has
 * a tooltip: the title's words stay where they
 * are, focusable so the keyboard reaches the line, and the line is the
 * one sentence saying what the title is for.
 */
export function HoverHint({
  hint,
  children,
}: {
  hint: string;
  children: ReactNode;
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span tabIndex={0}>{children}</span>
      </TooltipTrigger>
      <TooltipContent>{hint}</TooltipContent>
    </Tooltip>
  );
}

export function TooltipContent({
  className,
  sideOffset = 6,
  children,
  ...rest
}: ComponentProps<typeof Hint.Content>) {
  return (
    <Hint.Portal>
      <Hint.Content
        data-slot="tooltip-content"
        sideOffset={sideOffset}
        collisionPadding={8}
        className={cn(
          // Wide enough to be worth reading and narrow enough to stay a
          // tooltip: a task's last words run to a sentence or two.
          "z-50 max-w-72 px-2.5 py-1.5",
          "rounded-control bg-popover text-popover-foreground shadow-float",
          "text-small leading-snug text-balance",
          "data-[state=delayed-open]:animate-in data-[state=delayed-open]:fade-in-0",
          "data-[state=closed]:animate-out data-[state=closed]:fade-out-0",
          className,
        )}
        {...rest}
      >
        {children}
        <Hint.Arrow className="size-2.5 translate-y-[-1px] fill-popover" />
      </Hint.Content>
    </Hint.Portal>
  );
}
