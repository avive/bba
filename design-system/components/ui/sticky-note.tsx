// A STICKY NOTE AS A COMPONENT: a card made of paper, with its bottom
// right corner folded (`design/sticky-note.css` owns the look: the paper
// `--sticky` hands it, the cut corner, the fold in the cut, the shadow
// that holds it above the page), with the two voices written on it.
//
// Import `design/sticky-note.css` wherever this is used: without it the
// note has no paper, no fold and no states.

import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

/** The note: `sticky-note` for the look, `group` so a "..." on it can hide
 * until the pointer rests on it, and the room the writing keeps, with the
 * extra at the bottom right so a line never runs under the fold. */
export function StickyNote({ className, ...rest }: ComponentProps<"article">) {
  return (
    <article
      data-slot="sticky-note"
      className={cn("sticky-note group px-3 pt-2.5 pb-3", className)}
      {...rest}
    />
  );
}

/** The note's heading, in paper's own ink, never uppercased. */
export function StickyNoteName({ className, ...rest }: ComponentProps<"span">) {
  return (
    <span
      data-slot="sticky-note-name"
      className={cn(
        "min-w-0 flex-1 text-body font-semibold leading-snug text-sticky-foreground [overflow-wrap:break-word]",
        className,
      )}
      {...rest}
    />
  );
}

/** The note's one line, in the quieter of paper's two voices. */
export function StickyNoteLine({ className, ...rest }: ComponentProps<"p">) {
  return (
    <p
      data-slot="sticky-note-line"
      className={cn(
        "m-0 mt-1 text-small leading-normal text-sticky-quiet [overflow-wrap:break-word]",
        className,
      )}
      {...rest}
    />
  );
}
