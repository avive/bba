// A SEPARATOR: one hairline between two things that are not the same.
//
// shadcn's separator on Radix's primitive, wearing `--border`. Decorative
// by default, so a reader who cannot see it is not told about a line;
// `decorative={false}` makes it a real boundary the accessibility tree
// carries.

import * as SeparatorPrimitive from "@radix-ui/react-separator";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export function Separator({
  className,
  orientation = "horizontal",
  decorative = true,
  ...rest
}: ComponentProps<typeof SeparatorPrimitive.Root>) {
  return (
    <SeparatorPrimitive.Root
      data-slot="separator"
      decorative={decorative}
      orientation={orientation}
      className={cn(
        "shrink-0 bg-border",
        "data-[orientation=horizontal]:h-px data-[orientation=horizontal]:w-full",
        "data-[orientation=vertical]:h-full data-[orientation=vertical]:w-px",
        className,
      )}
      {...rest}
    />
  );
}
