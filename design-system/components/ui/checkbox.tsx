// A CHECKBOX: one choice gathered for a later submit, the box ticked or not
// until the person presses the form's own button. A setting that acts the
// moment it is flipped is a switch instead (`switch.tsx`).
//
// The browser's own checkbox, wearing the design system's tokens: it
// already carries
// the checked state the accessibility tree reads, Space, and a click on its
// label, so no primitive is taken for it. The tick is the accent, as the
// switch's on is.

import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export function Checkbox({
  className,
  ...rest
}: Omit<ComponentProps<"input">, "type">) {
  return (
    <input
      type="checkbox"
      data-slot="checkbox"
      className={cn(
        // `m-0` FIRST: `design/base.css` gives a bare checkbox a margin of
        // its own, and a component states everything it needs.
        "m-0 size-4 shrink-0 cursor-pointer accent-primary",
        "rounded-control outline-none",
        "focus-visible:ring-[3px] focus-visible:ring-ring",
        "disabled:cursor-not-allowed disabled:opacity-50",
        className,
      )}
      {...rest}
    />
  );
}
