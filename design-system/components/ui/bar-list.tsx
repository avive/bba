// A BAR LIST: a few named amounts compared at a glance, largest first.
//
// Tremor's bar list, wearing the design system's tokens. Each row is a bar whose
// length is its share of the largest, with the name on the bar and the
// amount at the right; the bars are one series in the first chart slot,
// as a single series always is (a value ramp on nominal categories burns
// the colour channel on what the length already says). Text wears text
// tokens and never the series colour.
//
// Sorted largest first unless the caller says the order is the point. A
// bar of nothing is a bar of nothing, not a sliver.

import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export interface ABar {
  label: string;
  value: number;
}

export function BarList({
  className,
  bars,
  unit,
  keepOrder = false,
  ...rest
}: Omit<ComponentProps<"div">, "children"> & {
  bars: ABar[];
  /** What the amounts are, said after each: "emails", "orders". */
  unit?: string | undefined;
  /** Keep the caller's order rather than sorting largest first. */
  keepOrder?: boolean;
}) {
  const sorted = keepOrder ? bars : [...bars].sort((a, b) => b.value - a.value);
  const largest = Math.max(0, ...sorted.map((bar) => bar.value));
  const say = (value: number) =>
    unit === undefined || unit === ""
      ? value.toLocaleString()
      : `${value.toLocaleString()} ${unit}`;
  return (
    <div
      data-slot="bar-list"
      className={cn("flex w-full gap-4 text-small", className)}
      {...rest}
    >
      <div className="relative flex min-w-0 flex-1 flex-col gap-1.5">
        {sorted.map((bar, index) => {
          const share =
            largest === 0 || bar.value <= 0
              ? 0
              : Math.max((bar.value / largest) * 100, 2);
          return (
            <div
              key={`${bar.label}-${index}`}
              className="relative flex h-8 items-center"
            >
              <div
                data-slot="bar"
                className="h-full rounded-control bg-chart-1/25"
                style={{ width: `${share}%` }}
                aria-hidden="true"
              />
              <p className="absolute left-2 m-0 max-w-full truncate pr-2 leading-none text-foreground">
                {bar.label}
              </p>
            </div>
          );
        })}
      </div>
      <div className="flex flex-col gap-1.5">
        {sorted.map((bar, index) => (
          <p
            key={`${bar.label}-${index}`}
            className="m-0 flex h-8 items-center justify-end leading-none tabular-nums text-foreground"
          >
            {say(bar.value)}
          </p>
        ))}
      </div>
    </div>
  );
}
