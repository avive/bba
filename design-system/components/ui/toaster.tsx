// THE TOASTER, in place of confirmation dialog boxes. sonner's, the
// toaster shadcn/ui ships with, wearing the design system's tokens. Mount
// it ONCE at the app's root, outside every route, so every screen says a
// passing confirmation the same way: a short line at the corner that goes
// on its own, never a dialog the person has to close.
//
// A toast is for what went right and needs nothing from the person:
// "Sent", "Copied"; and for a passing warning: what the app said about
// one act that is over once said, a send that did
// not go or an act refused. A state that holds until something changes
// stays beside what it is about, inline. Screens never call sonner themselves;
// they call `toast` from `@/lib/toast`, which drops a repeat of the same
// line within a moment.

import type { CSSProperties } from "react";
import { Toaster as Sonner } from "sonner";

/** The spinner of a pending toast takes the muted ink of either shade, not
 *  sonner's own light grey. */
const THE_SPINNERS_INK = {
  "--gray11": "var(--color-muted-foreground)",
} as CSSProperties;

export function Toaster() {
  return (
    <Sonner
      position="bottom-right"
      style={THE_SPINNERS_INK}
      offset="calc(1rem + env(safe-area-inset-bottom))"
      mobileOffset={{ bottom: "calc(1rem + env(safe-area-inset-bottom))" }}
      toastOptions={{
        unstyled: true,
        classNames: {
          toast: [
            // A NOTE AND NEVER A PILL, appearing from the bottom of the
            // screen: a card tall enough that one line still reads as a
            // note.
            "flex min-h-24 w-[min(24rem,calc(100vw-2rem))] items-center gap-3",
            "rounded-card bg-popover px-5 py-4 text-body text-popover-foreground shadow-float",
          ].join(" "),
          title: "font-medium",
          description: "text-small text-muted-foreground",
          // The icon's own box, which the pending toast's spinner fills.
          icon: "relative size-4 shrink-0 text-primary",
          // A SUCCESS'S CHECK MARK IS GREEN, the done colour of its wash.
          success: "[&_[data-icon]]:text-done",
        },
      }}
    />
  );
}
