// A DIALOG: something that has to be read and answered before anything
// else happens. shadcn's dialog, on Radix, wearing the design system's
// tokens.
//
// ⛔ NEVER `window.confirm`. The browser's own boxes cannot be styled, say
// the page's address rather than what is being asked, and read as a
// warning from the browser rather than a question from the app. This is
// the one thing a surface reaches for when an act needs a yes first.
//
// WHAT RADIX BRINGS, and what three hand-written boxes would each have to
// learn: focus moves into the dialog and is trapped there, Escape closes
// it, the page behind it cannot be scrolled or clicked, focus goes back
// where it came from, and a screen reader is told it is a dialog and read
// its title and its description.
//
// IT IS NEVER DISMISSED BY ACCIDENT WHERE THE ACT MATTERS. A dialog asking
// something that cannot be undone passes `heavy`, which stops a click on
// the surround and an Escape from closing it: the person answers one of
// the buttons. Everything else closes the ordinary ways.

import * as Box from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import type { ComponentProps } from "react";
import { Tooltip, TooltipContent, TooltipTrigger } from "./tooltip";
import { cn } from "@/lib/utils";

/* eslint-disable react-refresh/only-export-components -- the re-exported
   Radix roots ARE components; the rule cannot see through the alias. */

export const Dialog = Box.Root;
export const DialogTrigger = Box.Trigger;
export const DialogClose = Box.Close;

export function DialogContent({
  className,
  children,
  heavy = false,
  size = "question",
  ...rest
}: ComponentProps<typeof Box.Content> & {
  /** An act that cannot be undone: the surround and Escape do not close
   *  it, so the person answers rather than dismisses. */
  heavy?: boolean;
  /** `question` is the narrow box a question is asked in. `place` is a
   *  place the person visits and leaves, such as settings shown over the
   *  main screen with a close: the window less a 24px margin up to 1400
   *  by 1100, and all of a phone's, laid out by what goes in it, which
   *  scrolls its own parts. */
  size?: "question" | "place";
}) {
  return (
    <Box.Portal>
      <Box.Overlay
        data-slot="dialog-overlay"
        className={cn(
          "fixed inset-0 z-50 bg-black/40",
          "data-[state=open]:animate-in data-[state=open]:fade-in-0",
          "data-[state=closed]:animate-out data-[state=closed]:fade-out-0",
        )}
      />
      <Box.Content
        data-slot="dialog-content"
        // ⛔ SPREAD AND NOT `undefined`. This project forbids an explicit
        // `undefined` where a prop is optional, so a heavy dialog's two
        // refusals are spread in or left out whole.
        {...(heavy
          ? {
              onPointerDownOutside: (it: Event) => it.preventDefault(),
              onEscapeKeyDown: (it: KeyboardEvent) => it.preventDefault(),
            }
          : {})}
        className={cn(
          "fixed top-1/2 left-1/2 z-50 -translate-x-1/2 -translate-y-1/2",
          "max-h-[calc(100svh-2rem)]",
          size === "place"
            ? [
                "flex h-[min(68.75rem,calc(100svh-3rem))] w-[calc(100vw-3rem)] max-w-[87.5rem] overflow-hidden p-0",
                "max-sm:h-svh max-sm:max-h-svh max-sm:w-screen max-sm:max-w-none max-sm:rounded-none",
              ]
            : "grid w-[calc(100vw-2rem)] max-w-md gap-4 overflow-y-auto overscroll-contain p-6",
          "rounded-card bg-popover text-popover-foreground shadow-float",
          // Radix focuses the box itself when nothing inside can take the
          // focus yet (a place whose parts are still loading), and the
          // browser's own ring round a whole dialog says nothing.
          "outline-none",
          // It fades in and grows from a little under its size, and leaves
          // the same way, faster (`design/enter-and-exit.css`).
          "data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=open]:zoom-in-97",
          "data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=closed]:zoom-out-97",
          className,
        )}
        {...rest}
      >
        {children}
        {/* A HEAVY DIALOG OFFERS NO CORNER CROSS, since its own buttons
            are the whole of the answer and a cross is a third way out
            that says nothing about what it did. */}
        {!heavy && (
          <Tooltip>
            <TooltipTrigger asChild>
              <Box.Close
                data-slot="dialog-close"
                className={cn(
                  // ON THE TITLE'S LINE in a question: as tall as one line of the title's type and starting where
                  // the padding puts the title, so the cross centres on it.
                  size === "place"
                    ? "top-4 right-4 p-1"
                    : "top-6 right-5 flex h-lh items-center px-1 text-lead",
                  "absolute rounded-control text-faint",
                  // `design/base.css` dresses every bare button with a border
                  // and a ground; the cross states that it has neither.
                  "cursor-pointer border-0 bg-transparent",
                  "hover:text-foreground focus-visible:outline-none",
                  "focus-visible:ring-2 focus-visible:ring-ring",
                )}
              >
                <X className="size-4" />
                <span className="sr-only">Close</span>
              </Box.Close>
            </TooltipTrigger>
            <TooltipContent>Close</TooltipContent>
          </Tooltip>
        )}
      </Box.Content>
    </Box.Portal>
  );
}

/** The one line saying what is being asked. A dialog always has one, and a
 *  screen reader reads it on opening. */
export function DialogTitle({
  className,
  ...rest
}: ComponentProps<typeof Box.Title>) {
  return (
    <Box.Title
      data-slot="dialog-title"
      className={cn("m-0 text-lead font-semibold text-foreground", className)}
      {...rest}
    />
  );
}

/** What the person needs to know before answering. Radix points the
 *  dialog's own description at it, so a screen reader reads it too. */
export function DialogDescription({
  className,
  ...rest
}: ComponentProps<typeof Box.Description>) {
  return (
    <Box.Description
      data-slot="dialog-description"
      className={cn(
        "m-0 flex flex-col gap-3 text-small text-muted-foreground",
        className,
      )}
      {...rest}
    />
  );
}

/** The buttons, at the end, with the act that does the thing last: the
 *  reading order and the eye both end where the decision is. */
export function DialogButtons({ className, ...rest }: ComponentProps<"div">) {
  return (
    <div
      data-slot="dialog-buttons"
      className={cn(
        "flex flex-col-reverse gap-2 sm:flex-row sm:justify-end",
        className,
      )}
      {...rest}
    />
  );
}
