// TABS THAT LOOK AND FEEL LIKE BROWSER TABS, with the × on the right side
// of each tab.
//
// One tab is ONE surface carrying its name and its close, not two controls
// side by side. Radix gives the arrow keys, the roving focus and the ARIA;
// this file gives it the design system's look.
//
// THE CLOSE IS REACHED BY KEYBOARD THROUGH THE TAB ITSELF, not by focusing
// the ×. The × is a span inside the tab's own button and stays
// out of the tab order on purpose, since a focusable control nested inside
// a focusable `role="tab"` is its own trouble; Delete and Backspace on the
// focused tab close it, the way a browser's tab strip takes them, and the
// × is shown while the tab holds keyboard focus so the person can see the
// act is there.

import * as TabsPrimitive from "@radix-ui/react-tabs";
import { X } from "lucide-react";
import type { ComponentProps } from "react";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

/* eslint-disable react-refresh/only-export-components -- the re-exported
   Radix roots ARE components; the rule cannot see through the alias. */

export const Tabs = TabsPrimitive.Root;

/** THE KEYS THAT CLOSE A FOCUSED TAB, which is how a keyboard reaches the
 * close at all. Delete and Backspace, the pair a browser's own
 * tab strip takes. */
export function theKeyClosesTheTab(key: string): boolean {
  return key === "Delete" || key === "Backspace";
}

export function TabsList({
  className,
  ...rest
}: ComponentProps<typeof TabsPrimitive.List>) {
  return (
    <TabsPrimitive.List
      data-slot="tabs-list"
      className={cn(
        // NO RULE UNDER THE STRIP. A line separates the strip from a flat
        // page; over the wallpaper it reads as a scratch across the
        // picture, and each tab already has its own edge.
        // AS TALL AS A NEIGHBOURING PANE'S OWN BAR, AND ITS TABS ON THE
        // SAME LINE as the title and the menu in that bar. The bottom
        // padding is what puts the tabs' centre on the title's rather than
        // the box's.
        "flex min-h-[61px] shrink-0 items-center gap-px px-2.5 pt-1.5 pb-3",
        // ON A PHONE THE STRIP SCROLLS SIDEWAYS AND EACH TAB KEEPS ITS NAME:
        // four tabs squeezed into a phone's width read "M...". There is no
        // pane's bar beside it to line up with, so it is only as tall as its
        // tabs.
        "max-[60rem]:min-h-0 max-[60rem]:overflow-x-auto max-[60rem]:px-2 max-[60rem]:pb-1.5",
        "max-[60rem]:[scrollbar-width:none] max-[60rem]:*:shrink-0",
        className,
      )}
      {...rest}
    />
  );
}

export function TabsTrigger({
  hint,
  ...rest
}: ComponentProps<typeof TabsPrimitive.Trigger> & {
  /** Given when the tab can be closed; the × appears at its right end. */
  onClose?: () => void;
  closeLabel?: string;
  /** What the tab shows, said on a hover or a focus, since every title
   *  has a tooltip. The whole tab is the trigger,
   *  since a focusable part inside a tab is its own trouble. */
  hint?: string;
}) {
  if (!hint) return <TheTab {...rest} />;
  // THE TOOLTIP HANGS ON A WRAPPER, NEVER ON THE TAB: Radix writes the
  // props it is handed over its own, so a tooltip trigger's `data-state`
  // ("closed") would replace the tab's ("active") and the open tab would
  // lose its look. The wrapper is the tab's own size, so the tooltip stands
  // by the tab, and the tab's hover and focus reach it by bubbling.
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="flex min-w-0">
          <TheTab {...rest} />
        </span>
      </TooltipTrigger>
      <TooltipContent>{hint}</TooltipContent>
    </Tooltip>
  );
}

function TheTab({
  className,
  children,
  onClose,
  closeLabel,
  onKeyDown,
  ...rest
}: ComponentProps<typeof TabsPrimitive.Trigger> & {
  onClose?: () => void;
  closeLabel?: string;
}) {
  return (
    <TabsPrimitive.Trigger
      data-slot="tabs-trigger"
      // A KEYBOARD CLOSES THE TAB. The ×
      // is a span inside this button: Radix's roving tabindex focuses the
      // TAB, never the × (it is `tabIndex={-1}` and out of the tab order
      // on purpose, since a focusable control nested inside a focusable
      // `role="tab"` is its own problem), so without this a keyboard-only
      // person would have no way to close a tab at all. Delete and Backspace on the focused tab are what a
      // browser's own tab strip takes, so they are what this takes.
      onKeyDown={(event) => {
        onKeyDown?.(event);
        if (event.defaultPrevented || !onClose) return;
        if (!theKeyClosesTheTab(event.key)) return;
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }}
      className={cn(
        "group relative flex min-w-0 max-w-60 items-center",
        // THE BOTTOM CORNERS ARE SQUARE, and stated: `design/base.css`
        // gives every button `border-radius: 8px`, and
        // `rounded-t-*` sets only the top two, so the bottom two stayed
        // round (`9px 9px 8px 8px` in a browser) and the tab floated above
        // the line like a button instead of reading as a tab.
        "rounded-t-[9px] rounded-b-none",
        "cursor-pointer border-0 bg-transparent p-0 outline-none",
        // EVERY TAB'S NAME IN THE TEXT COLOUR, NOT THE MUTED ONE: white in
        // dark mode and black in light mode. The strip sits on the
        // wallpaper, where the muted grey is too faint to read; the open
        // tab is told apart by its pill and its weight.
        "text-small text-foreground",
        "transition-[background-color,color,box-shadow] duration-150",
        "hover:bg-accent",
        // THE OPEN TAB IS A PILL, NOT A TAB JOINED TO A PANEL. Square
        // bottom corners, a border on three sides and a pixel of overlap
        // would join it to a panel below the way a browser's front tab
        // joins its page, but there is nothing to join: the strip has no
        // rule and the wallpaper is behind it, so that treatment leaves a
        // white slab hanging in the bar.
        //
        // Rounded all round, the card's ground at the translucency every
        // other floating surface uses, and the same lift, so it belongs to
        // the same family as the bubbles, the lanes and the composer.
        "data-[state=active]:rounded-[9px]",
        "data-[state=active]:text-foreground data-[state=active]:font-medium",
        "data-[state=active]:bg-[color-mix(in_srgb,var(--card)_72%,transparent)]",
        "data-[state=active]:backdrop-blur-[20px]",
        "data-[state=active]:shadow-bubble",
        "data-[state=active]:border",
        "data-[state=active]:border-[color-mix(in_srgb,var(--foreground)_10%,transparent)]",
        "focus-visible:ring-[3px] focus-visible:ring-ring",
        className,
      )}
      {...rest}
    >
      <span
        className={cn(
          "min-w-0 max-w-48 overflow-hidden text-ellipsis whitespace-nowrap",
          onClose ? "py-1.5 pl-3 pr-1" : "px-3 py-1.5",
        )}
      >
        {children}
      </span>
      {onClose && (
        // The × is quiet until the pointer is on the tab or the tab is the
        // open one, as a browser's is; on a touch screen it is always
        // shown, since there is no pointer to rest anywhere. IT NAMES ITSELF
        // ON A HOVER, as every button does, and keeps the tab's own hint
        // from opening over it.
        <Tooltip>
          <TooltipTrigger asChild>
            <span
              role="button"
              tabIndex={-1}
              aria-label={closeLabel}
              className={cn(
                "mr-1.5 ml-0.5 flex size-5 shrink-0 items-center justify-center",
                "rounded-[5px] text-faint opacity-0 transition-opacity duration-100",
                "group-hover:opacity-100 group-data-[state=active]:opacity-100",
                // AND SHOWN WHEN THE TAB IS REACHED BY KEYBOARD, so the way to
                // close it is visible to the person who can now do it: without
                // this the × stays at zero opacity for a keyboard-only person
                // even while its tab holds focus.
                "group-focus-visible:opacity-100",
                "hover:bg-accent hover:text-foreground",
                "[@media(hover:none)]:opacity-100",
                // A FINGER'S TARGET: on a touch screen the × reaches past its
                // drawn edge, unseen, 10px up and down and 8px to each side, so
                // it takes little of the name beside it.
                "relative pointer-coarse:after:absolute pointer-coarse:after:-inset-y-2.5 pointer-coarse:after:-inset-x-2 pointer-coarse:after:content-['']",
              )}
              onPointerMove={(event) => event.stopPropagation()}
              onPointerDown={(event) => {
                // The tab must not be selected on the way to closing it.
                event.preventDefault();
                event.stopPropagation();
              }}
              onClick={(event) => {
                event.preventDefault();
                event.stopPropagation();
                onClose();
              }}
            >
              <X className="size-3.5" aria-hidden="true" />
            </span>
          </TooltipTrigger>
          <TooltipContent>Close tab</TooltipContent>
        </Tooltip>
      )}
    </TabsPrimitive.Trigger>
  );
}
