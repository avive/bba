// A STAT: one number that changes what the person does, with the label
// that says what it counts and a note that says how it moved.
//
// Tremor's KPI card, wearing the design system's tokens. The value is the
// loud thing,
// set in the system sans on PROPORTIONAL figures (never tabular: equal
// width digits make a standalone `121` look loose at display size), the
// label sits over it in the quiet voice, the note under it quieter still.
// `hero` is the ONE number a page leads with, a step larger; the other
// tones colour the value the way a state is coloured everywhere: `good`,
// `warning`, `attention`. A row of these is a `StatRow`, which wraps at
// phone width.

import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

const statValue = cva(
  "m-0 font-semibold leading-none tracking-tight proportional-nums",
  {
    variants: {
      tone: {
        quiet: "text-title text-foreground",
        hero: "text-display text-foreground",
        good: "text-title text-done-ink",
        warning: "text-title text-asking-ink",
        attention: "text-title text-destructive",
      },
    },
    defaultVariants: { tone: "quiet" },
  },
);

export type StatTone = NonNullable<VariantProps<typeof statValue>["tone"]>;

export function Stat({
  className,
  label,
  value,
  note,
  tone,
  ...rest
}: Omit<ComponentProps<"div">, "children"> &
  VariantProps<typeof statValue> & {
    label: string;
    value: string;
    note?: string | undefined;
  }) {
  return (
    <div
      data-slot="stat"
      className={cn(
        "flex min-w-0 flex-col gap-1.5 rounded-card bg-card px-4 py-3 shadow-rest",
        className,
      )}
      {...rest}
    >
      <p className="m-0 text-small leading-snug text-muted-foreground">
        {label}
      </p>
      <p className={statValue({ tone })}>{value}</p>
      {note !== undefined && note !== "" && (
        <p className="m-0 text-tiny leading-snug text-muted-foreground">
          {note}
        </p>
      )}
    </div>
  );
}

/** A row of stats: as many across as fit, two on a phone. */
export function StatRow({ className, ...rest }: ComponentProps<"div">) {
  return (
    <div
      data-slot="stat-row"
      className={cn(
        "grid grid-cols-2 gap-3 md:grid-cols-[repeat(auto-fit,minmax(10rem,1fr))]",
        className,
      )}
      {...rest}
    />
  );
}
