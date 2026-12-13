// A SWITCH: one setting that is on or off, and acts the moment it is
// flipped. A checkbox is a choice gathered for a later submit; a
// switch is the setting itself.
//
// shadcn's switch on Radix's primitive, wearing the design system's
// tokens. Radix gives
// the `role="switch"`, the checked state the accessibility tree carries,
// Space and Enter, and the focus ring's reach; this file gives it the look.
// On is the accent, as a Mac's switch is.

import * as SwitchPrimitive from "@radix-ui/react-switch";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export function Switch({
  className,
  ...rest
}: ComponentProps<typeof SwitchPrimitive.Root>) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      className={cn(
        "peer inline-flex h-6 w-10 shrink-0 cursor-pointer items-center rounded-full p-0.5",
        "border border-transparent outline-none",
        "transition-[background-color,box-shadow] duration-150",
        "data-[state=checked]:bg-primary data-[state=unchecked]:bg-input",
        "focus-visible:ring-[3px] focus-visible:ring-ring",
        "disabled:cursor-not-allowed disabled:opacity-50",
        className,
      )}
      {...rest}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className={cn(
          // WHITE IN BOTH SHADES, as a Mac's is: the card's own dark would
          // vanish into the off track in the dark shade.
          "pointer-events-none block size-5 rounded-full bg-primary-foreground shadow-rest",
          "transition-transform duration-150",
          "data-[state=checked]:translate-x-4 data-[state=unchecked]:translate-x-0",
        )}
      />
    </SwitchPrimitive.Root>
  );
}
