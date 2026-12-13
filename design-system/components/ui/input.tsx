// A FIELD. shadcn's input, wearing the design system's tokens.
//
// It states everything it needs, the way every component here does:
// `design/base.css` still dresses a bare `<input>`, and anything a component
// leaves unstated is decided by whatever rule happens to reach it.

import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export function Input({ className, type, ...rest }: ComponentProps<"input">) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        "flex h-9 w-full min-w-0 px-3 py-1",
        // ON A TOUCH SCREEN A FIELD IS NEVER UNDER 16PX: a phone's Safari
        // zooms the page into a smaller one when it is tapped.
        "font-sans text-body pointer-coarse:text-field-touch text-foreground bg-card",
        "rounded-control border border-input outline-none",
        "placeholder:text-muted-foreground",
        "transition-[border-color,box-shadow] duration-150",
        "focus-visible:border-primary focus-visible:ring-[3px] focus-visible:ring-ring",
        "disabled:pointer-events-none disabled:opacity-50",
        "aria-invalid:border-destructive",
        className,
      )}
      {...rest}
    />
  );
}

/** The same field, for words that run to more than a line.
 *
 *  `bare` is the field inside a box that is itself the control, the chat's
 *  composer being the one: the box carries the border, the ground and the
 *  focus, so the words inside it have none of their own, and two rings
 *  around one thing is one too many. It grows with what is typed, up to
 *  most of the screen; a browser that cannot grow a field keeps the drag
 *  handle instead, since taking both away would leave a long message in a
 *  slot nobody can open. */
export function Textarea({
  className,
  look = "field",
  ...rest
}: ComponentProps<"textarea"> & { look?: "field" | "bare" }) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        "flex w-full min-w-0 field-sizing-content",
        // Never under 16px on a touch screen, as the field above.
        "font-sans text-body pointer-coarse:text-field-touch text-foreground outline-none",
        "placeholder:text-muted-foreground",
        "disabled:pointer-events-none disabled:opacity-50",
        look === "field" && [
          "px-3 py-2 bg-card rounded-control border border-input resize-none",
          "transition-[border-color,box-shadow] duration-150",
          "focus-visible:border-primary focus-visible:ring-[3px] focus-visible:ring-ring",
        ],
        look === "bare" && [
          "px-0.5 pt-0.5 pb-0 m-0 bg-transparent border-0 rounded-none shadow-none",
          "max-h-[40vh] resize-y supports-[field-sizing:content]:resize-none",
        ],
        className,
      )}
      {...rest}
    />
  );
}
