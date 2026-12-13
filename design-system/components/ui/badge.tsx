// A BADGE: one word that says what state a thing is in, on a pill.
//
// shadcn's badge, wearing the design system's tokens, with the tones a
// document names: `neutral` says nothing about state, `info` is the
// work in hand, `good` is done, `warning` is waiting on a person, and
// `attention` is what is wrong. COLOUR SAYS WHAT STATE SOMETHING IS IN and
// nothing else, so each tone is its state's opaque pill from
// `design/tokens.css` (`--pill-*`, the hue two fifths into its paper, with
// the sticky note's dark ink), never a colour of its own.
//
// EVERY PILL'S WORDS ARE UPPERCASE, so every pill reads the same: 11px,
// semibold, a little letter spacing, with the same room around them. A
// pill whose words
// are the user's own data, a file's name, keeps its case with `normal-case`,
// since an uppercased name is not the file's name.

import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

/* eslint-disable react-refresh/only-export-components -- `badgeTones` is
   the tone recipe, which a part that borrows a badge's look needs. */

const badge = cva(
  [
    "inline-flex w-fit shrink-0 items-center justify-center gap-1 whitespace-nowrap",
    "rounded-full border border-transparent px-2.5 py-1 text-micro font-semibold leading-tight uppercase tracking-wide",
    "[&>svg]:pointer-events-none [&>svg]:size-3",
  ],
  {
    variants: {
      tone: {
        neutral: "bg-(--pill-grey) text-sticky-foreground",
        info: "bg-(--pill-blue) text-sticky-foreground",
        good: "bg-(--pill-green) text-sticky-foreground",
        warning: "bg-(--pill-orange) text-sticky-foreground",
        attention: "bg-(--pill-red) text-sticky-foreground",
        // A TASK ENDED AT A LIMIT: amber, so it is never the red of a
        // failure nor the orange of a task waiting on the user.
        limit: "bg-(--pill-amber) text-sticky-foreground",
        // SOLID, for a pill that leads a card: the state's ink as the fill
        // and white on it.
        infoSolid: "bg-working-ink text-primary-foreground",
        goodSolid: "bg-done-ink text-primary-foreground",
        warningSolid: "bg-asking-ink text-primary-foreground",
        // ON PAPER, for a pill that says what KIND a thing is on a card
        // whose paper already carries the hue: the paper's own ink held
        // back for the fill and whole for the words, since the paper stays
        // light in the dark shade and the app's inks would turn white on it.
        paper: "bg-sticky-foreground/10 text-sticky-foreground",
        // SOLID GREEN ON PAPER, for a pill that says a thing on a note is
        // on. The paper's own green, which holds in both shades as the
        // paper does, with white words.
        goodOnPaper: "bg-sticky-done-ink text-primary-foreground",
      },
    },
    defaultVariants: { tone: "neutral" },
  },
);

export type BadgeTone = NonNullable<VariantProps<typeof badge>["tone"]>;

export function Badge({
  className,
  tone,
  ...rest
}: ComponentProps<"span"> & VariantProps<typeof badge>) {
  return (
    <span
      data-slot="badge"
      className={cn(badge({ tone }), className)}
      {...rest}
    />
  );
}

export { badge as badgeTones };
