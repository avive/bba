// A CALLOUT: the one block on a page that says "this first".
//
// Tremor's callout, wearing the design system's tokens: a title in the tone's ink, the
// words under it, the tone's wash behind both. The tones are the badge's,
// since a state has one colour wherever it is said: `attention` for what
// needs the person now, `warning` for what waits on them, `good` for what
// went well, `info` for what is worth knowing, `neutral` for a plain note
// set apart.
//
// AT MOST ONE ATTENTION CALLOUT ON A PAGE: emphasis is scarce, and two
// things that both need the person first is nothing that needs them
// first. The creator's source keeps that rule; the component draws whatever
// it is handed.

import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

const callout = cva(
  "flex flex-col gap-1.5 overflow-hidden rounded-card px-4 py-3 text-body leading-snug",
  {
    variants: {
      tone: {
        neutral: "bg-muted text-foreground",
        info: "bg-working-wash text-foreground",
        good: "bg-done-wash text-foreground",
        warning: "bg-asking-wash text-foreground",
        attention: "bg-destructive/10 text-foreground",
      },
    },
    defaultVariants: { tone: "info" },
  },
);

const calloutTitle = cva("m-0 text-body font-semibold leading-snug", {
  variants: {
    tone: {
      neutral: "text-foreground",
      info: "text-working-ink",
      good: "text-done-ink",
      warning: "text-asking-ink",
      attention: "text-destructive",
    },
  },
  defaultVariants: { tone: "info" },
});

export type CalloutTone = NonNullable<VariantProps<typeof callout>["tone"]>;

export function Callout({
  className,
  tone,
  title,
  children,
  ...rest
}: Omit<ComponentProps<"aside">, "title"> &
  VariantProps<typeof callout> & {
    title?: string | undefined;
    children?: ReactNode;
  }) {
  return (
    <aside
      data-slot="callout"
      className={cn(callout({ tone }), className)}
      {...rest}
    >
      {title !== undefined && title !== "" && (
        <p className={calloutTitle({ tone })}>{title}</p>
      )}
      {children !== undefined && <div className="min-w-0">{children}</div>}
    </aside>
  );
}
