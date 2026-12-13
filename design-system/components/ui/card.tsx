// A CARD: the surface everything on the board sits on, and the one a
// screen puts a block of related things in.
//
// It rests on its ground with a hairline and a whisper of shadow, one
// radius, and no border of its own. `interactive` is for a card a person
// can act on: it lifts under the pointer and says so with the cursor.

import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export function Card({
  className,
  interactive = false,
  ...rest
}: ComponentProps<"article"> & { interactive?: boolean }) {
  return (
    <article
      data-slot="card"
      className={cn(
        // EVERY CARD SITS ON THE WALLPAPER, so the rest shadow is the wallpaper's weight rather than the flat page's
        // hairline-and-a-whisper. One line here covers every card in the
        // app, which is the whole reason cards go through this component.
        "rounded-card bg-card text-card-foreground shadow-on-wallpaper",
        "transition-shadow duration-150",
        interactive && "cursor-pointer hover:shadow-float",
        className,
      )}
      {...rest}
    />
  );
}
