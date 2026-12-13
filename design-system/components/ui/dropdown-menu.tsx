// THE MENU BEHIND A "..." . shadcn's dropdown menu, on Radix, wearing
// the design system's tokens.
//
// It replaces three hand-written menus that each had to learn the same
// lessons the hard way: a list clipped by a scrolling lane, a list left
// floating when the page moved under it, a list that could not be reached
// by the keyboard. Radix's own positioning keeps it beside its button,
// flips it when the viewport is short, and returns focus where it was.

import * as Menu from "@radix-ui/react-dropdown-menu";
import { Check } from "lucide-react";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

/* eslint-disable react-refresh/only-export-components -- the re-exported
   Radix roots ARE components; the rule cannot see through the alias. */

export const DropdownMenu = Menu.Root;
export const DropdownMenuTrigger = Menu.Trigger;
export const DropdownMenuRadioGroup = Menu.RadioGroup;

export function DropdownMenuContent({
  className,
  sideOffset = 4,
  ...rest
}: ComponentProps<typeof Menu.Content>) {
  return (
    <Menu.Portal>
      <Menu.Content
        data-slot="dropdown-menu-content"
        sideOffset={sideOffset}
        className={cn(
          "z-50 min-w-40 max-h-(--radix-dropdown-menu-content-available-height)",
          "overflow-y-auto overscroll-contain p-1.5",
          "rounded-card bg-popover text-popover-foreground shadow-float",
          "data-[state=open]:animate-in data-[state=open]:fade-in-0",
          "data-[state=closed]:animate-out data-[state=closed]:fade-out-0",
          className,
        )}
        {...rest}
      />
    </Menu.Portal>
  );
}

/** WHERE THE POINTER OR THE KEYBOARD RESTS, a soft grey under the item
 *  rather than a block of colour, with an icon beside every act, so a
 *  list of acts reads calm. */
const resting = "focus:bg-accent focus:text-accent-foreground";

/** AN ITEM'S PICTURE, in the quieter ink until its item is under the
 *  pointer, sized once for every item kind. */
const itsPicture = [
  "[&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  "[&_svg]:text-muted-foreground focus:[&_svg]:text-accent-foreground",
].join(" ");

export function DropdownMenuItem({
  className,
  destructive = false,
  ...rest
}: ComponentProps<typeof Menu.Item> & {
  /** The act that cannot be undone reads in the colour that says so, its
   *  picture too. */
  destructive?: boolean;
}) {
  return (
    <Menu.Item
      data-slot="dropdown-menu-item"
      data-destructive={destructive || undefined}
      className={cn(
        "flex items-center gap-2.5 px-2.5 py-2 select-none outline-none",
        "text-body rounded-control cursor-pointer",
        resting,
        itsPicture,
        "data-[destructive]:text-destructive data-[destructive]:[&_svg]:text-destructive",
        "data-[destructive]:focus:bg-destructive/10 data-[destructive]:focus:text-destructive",
        "data-[destructive]:focus:[&_svg]:text-destructive",
        "data-disabled:pointer-events-none data-disabled:opacity-50",
        className,
      )}
      {...rest}
    />
  );
}

/** One of several choices where exactly one holds: the chosen one carries
 *  a check in the gutter every item leaves room for, so the list does not
 *  shift when the choice moves. */
export function DropdownMenuRadioItem({
  className,
  children,
  ...rest
}: ComponentProps<typeof Menu.RadioItem>) {
  return (
    <Menu.RadioItem
      data-slot="dropdown-menu-radio-item"
      className={cn(
        "relative flex items-center gap-2.5 py-2 pr-2.5 pl-7 select-none outline-none",
        "text-body rounded-control cursor-pointer",
        resting,
        itsPicture,
        "data-disabled:pointer-events-none data-disabled:opacity-50",
        className,
      )}
      {...rest}
    >
      <span className="pointer-events-none absolute left-2 flex size-3.5 items-center justify-center">
        <Menu.ItemIndicator>
          <Check className="size-3.5" aria-label="chosen" />
        </Menu.ItemIndicator>
      </span>
      {children}
    </Menu.RadioItem>
  );
}

/** One of several choices that are each on or off on their own: one that is
 *  on carries a check in the same gutter a radio item's choice does. */
export function DropdownMenuCheckboxItem({
  className,
  children,
  ...rest
}: ComponentProps<typeof Menu.CheckboxItem>) {
  return (
    <Menu.CheckboxItem
      data-slot="dropdown-menu-checkbox-item"
      className={cn(
        "relative flex items-center gap-2.5 py-2 pr-2.5 pl-7 select-none outline-none",
        "text-body rounded-control cursor-pointer",
        resting,
        itsPicture,
        "data-disabled:pointer-events-none data-disabled:opacity-50",
        className,
      )}
      {...rest}
    >
      <span className="pointer-events-none absolute left-2 flex size-3.5 items-center justify-center">
        <Menu.ItemIndicator>
          <Check className="size-3.5" aria-label="on" />
        </Menu.ItemIndicator>
      </span>
      {children}
    </Menu.CheckboxItem>
  );
}

export function DropdownMenuSeparator({
  className,
  ...rest
}: ComponentProps<typeof Menu.Separator>) {
  return (
    <Menu.Separator
      data-slot="dropdown-menu-separator"
      className={cn("-mx-1 my-1 h-px bg-border", className)}
      {...rest}
    />
  );
}

/** What a surface says when its commands are not settled yet: a line, not
 *  an empty list. */
export function DropdownMenuNote({ className, ...rest }: ComponentProps<"p">) {
  return (
    <p
      data-slot="dropdown-menu-note"
      className={cn(
        "m-0 px-2.5 py-2 text-body text-muted-foreground whitespace-nowrap",
        className,
      )}
      {...rest}
    />
  );
}
