// A BUTTON. shadcn's component, on Radix's Slot, wearing the design
// system's tokens.
//
// Eight looks, and they mean different things: `primary` is the one action
// a screen wants (never two on a screen), `secondary` is a real action
// beside it, `ghost` is a control that lives in a toolbar or a menu,
// `quiet` is a word that acts, `destructive` is an action that cannot be
// undone, a red frame and red text on the card ground wherever it stands
// on a page,
// `destructiveFilled` is the solid red last button that confirms such an
// action in a dialog, `waiting` points the user at a question still asking
// them, and `answer` submits a question.
//
// Every class here names a token rather than a value, so the whole app
// changes when `design/tokens.css` does.
//
// EVERY BUTTON STATES WHAT IT DOES ON A HOVER: `hint` is that one
// sentence, drawn as the design system's tooltip, which opens on a hover
// or a keyboard focus.

import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { Tooltip, TooltipContent, TooltipTrigger } from "./tooltip";
import { cn } from "@/lib/utils";

/* eslint-disable react-refresh/only-export-components -- `buttonLooks` is
   the variant recipe, which a link styled as a button needs. */

const button = cva(
  // Tailwind's reset is not imported yet, so a button states its own
  // ground and border rather than inheriting one.
  [
    "inline-flex items-center justify-center gap-2 shrink-0 whitespace-nowrap",
    "font-sans text-body font-medium leading-none cursor-pointer border border-transparent",
    "transition-[background-color,border-color,color,box-shadow] duration-150",
    "outline-none focus-visible:ring-[3px] focus-visible:ring-ring",
    "disabled:pointer-events-none disabled:opacity-50",
    // `p-0` FIRST, and it matters: `design/base.css` gives every
    // button `padding: .55rem 1rem`, and on a 2rem icon button that
    // leaves a content box of zero width, which shrank the icon inside
    // it to nothing at all. Each size states its
    // own padding after this, and Tailwind orders the shorthand before
    // the axis, so `px-4` still wins where a size sets one.
    "p-0",
    // And an icon never shrinks, whatever the box around it does.
    "[&_svg]:pointer-events-none [&_svg]:shrink-0",
    "[&_svg:not([class*='size-'])]:size-4",
  ],
  {
    variants: {
      look: {
        primary: "bg-primary text-primary-foreground hover:brightness-95",
        secondary:
          "bg-card text-foreground border-border hover:border-primary/60",
        // A toolbar control that is on (bold, an alignment, a list) keeps
        // the ground its hover has, so it reads as pressed.
        ghost:
          "bg-transparent text-foreground hover:bg-accent aria-pressed:bg-accent",
        quiet: "bg-transparent text-muted-foreground hover:text-foreground",
        // The same card ground as `secondary`, so a red button beside a
        // Pause never reads as see-through, and its hover tint mixes into
        // that ground rather than replacing it with a wash.
        destructive:
          "bg-card text-destructive border-destructive hover:bg-[color-mix(in_srgb,var(--destructive)_10%,var(--card))]",
        destructiveFilled:
          "bg-destructive text-destructive-foreground hover:brightness-95",
        // A QUESTION WAITING for the person somewhere they cannot see,
        // which the tap brings into view.
        waiting:
          "bg-question-waiting text-question-waiting-foreground hover:brightness-95",
        // A QUESTION'S SUBMIT, in the green of the boxes it sends.
        answer: "bg-done text-primary-foreground hover:brightness-95",
      },
      size: {
        default: "h-9 px-4 rounded-control",
        small: "h-8 px-3 text-small rounded-control",
        wide: "h-10 px-5 w-full rounded-control",
        // A CHOICE WHOSE LABEL IS A SENTENCE, such as an option on a
        // question: it never runs past the box it stands in, the words
        // wrap and the button grows downward, and the tick stays beside
        // the first line.
        option:
          "h-auto min-h-8 max-w-full px-3 py-1.5 text-small leading-snug rounded-control items-start justify-start whitespace-normal text-left [&_svg]:mt-px",
        icon: "size-8 rounded-control",
        // WORDS THAT ACT: a block of text read as text, such as a question
        // cut short on a board card, whose press opens where the whole of
        // it is. No box, the words wrap, and the whole width presses.
        words:
          "h-auto w-full p-0 text-small font-normal leading-snug whitespace-normal text-left items-start justify-start",
      },
    },
    defaultVariants: { look: "secondary", size: "default" },
  },
);

export function Button({
  className,
  look,
  size,
  asChild = false,
  hint,
  ...rest
}: ComponentProps<"button"> &
  VariantProps<typeof button> & {
    /** Render the child element instead, carrying these classes: a link
     *  that acts as a button keeps being a link. */
    asChild?: boolean;
    /** What the button does, in one sentence, shown on a hover or a
     *  focus. */
    hint?: string;
  }) {
  const As = asChild ? Slot : "button";
  const drawn = (
    <As
      data-slot="button"
      className={cn(button({ look, size }), className)}
      {...rest}
    />
  );
  if (hint === undefined) return drawn;
  // A FOCUS THE KEYBOARD MADE OPENS THE HINT; a focus a dialog or a screen
  // moved there on opening does not, so no tooltip covers a dialog the
  // moment it appears. Radix skips its own open when the event is
  // already prevented.
  return (
    <Tooltip>
      <TooltipTrigger
        asChild
        onFocus={(event) => {
          if (!event.currentTarget.matches(":focus-visible")) {
            event.preventDefault();
          }
        }}
      >
        {drawn}
      </TooltipTrigger>
      <TooltipContent>{hint}</TooltipContent>
    </Tooltip>
  );
}

/** The same looks, for an element that is not a button: a router link
 *  that acts as one. */
export { button as buttonLooks };
