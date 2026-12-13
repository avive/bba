// A CHART'S FRAME: what every chart on a page is drawn inside.
//
// shadcn's chart wrapper over Recharts, wearing the design system's
// tokens. The frame
// sets the chrome once, so no chart decides its own: axis text in the
// muted ink, a hairline solid grid in `--border` (never dashed, which
// reads as a threshold), the tooltip cursor a wash, every mark's outline
// off. Each series wears one of the six chart slots BY ITS POSITION, in
// the order `design/tokens.css` declares, never cycled past six: the
// `ChartConfig` names each series' label and its slot, and the frame
// writes the slot's token onto the chart as `--color-<series>` so a mark
// names its colour by role and the two shades swap in one place.
//
// THE TOOLTIP AND THE LEGEND ARE THE FRAME'S TOO: a tooltip on every mark
// so no value is read from colour alone, and a legend whenever two or
// more series share a plot, since identity is never carried by hue
// alone. A single series needs no legend box: the chart's title already
// says what is plotted.

import * as Recharts from "recharts";
import type { TooltipValueType } from "recharts";
import {
  createContext,
  useContext,
  useId,
  useMemo,
  type ComponentProps,
  type CSSProperties,
  type ReactNode,
} from "react";
import { cn } from "@/lib/utils";

/* eslint-disable react-refresh/only-export-components -- the slot helper
   and the config type belong beside the frame that reads them. */

/** How many series slots the tokens declare. A ninth series is never a
 * generated hue: it folds into the rest or becomes another chart. */
export const CHART_SLOTS = 6;

/** The token a series in a given position wears. */
export function theSlot(index: number): string {
  return `var(--chart-${(index % CHART_SLOTS) + 1})`;
}

export type ChartConfig = Record<
  string,
  {
    label?: ReactNode;
    /** The colour, as a token reference: `var(--chart-2)`. */
    color?: string;
  }
>;

const ChartContext = createContext<{ config: ChartConfig } | null>(null);

function useChart() {
  const context = useContext(ChartContext);
  if (context === null) {
    throw new Error("a chart part must sit inside a ChartContainer");
  }
  return context;
}

/** A frame that fits its box: the live page's, sized by the box around
 * it. */
export function ChartContainer({
  id,
  className,
  children,
  config,
  ...rest
}: ComponentProps<"div"> & {
  config: ChartConfig;
  children: ComponentProps<typeof Recharts.ResponsiveContainer>["children"];
}) {
  const uniqueId = useId();
  const chartId = `chart-${id ?? uniqueId.replace(/:/g, "")}`;
  const vars = useMemo(() => theSeriesVariables(config), [config]);
  return (
    <ChartContext.Provider value={{ config }}>
      <div
        data-slot="chart"
        data-chart={chartId}
        className={cn(chartChrome, "aspect-video w-full", className)}
        style={vars}
        {...rest}
      >
        <Recharts.ResponsiveContainer>{children}</Recharts.ResponsiveContainer>
      </div>
    </ChartContext.Provider>
  );
}

/** A frame of a fixed size: the download's, where nothing measures a box
 * and the chart is drawn once at the width a page prints at. */
export function FixedChartContainer({
  className,
  children,
  config,
  width,
  height,
  ...rest
}: ComponentProps<"div"> & {
  config: ChartConfig;
  width: number;
  height: number;
  children: ReactNode;
}) {
  const vars = useMemo(() => theSeriesVariables(config), [config]);
  return (
    <ChartContext.Provider value={{ config }}>
      <div
        data-slot="chart"
        className={cn(chartChrome, className)}
        style={{ ...vars, width, height }}
        {...rest}
      >
        {children}
      </div>
    </ChartContext.Provider>
  );
}

/** The series colours as custom properties on the chart's own element, so
 * a mark says `var(--color-awaiting)` and the token behind it swaps with
 * the shade. Inline variables, never a style element with text in it: a
 * page renders nothing a string wrote. */
function theSeriesVariables(config: ChartConfig): CSSProperties {
  const vars: Record<string, string> = {};
  for (const [key, one] of Object.entries(config)) {
    if (one.color !== undefined) vars[`--color-${key}`] = one.color;
  }
  return vars as CSSProperties;
}

const chartChrome = cn(
  "flex justify-center text-tiny text-muted-foreground",
  "[&_.recharts-cartesian-axis-tick_text]:fill-muted-foreground",
  "[&_.recharts-cartesian-grid_line[stroke='#ccc']]:stroke-border",
  "[&_.recharts-curve.recharts-tooltip-cursor]:stroke-border",
  "[&_.recharts-dot[stroke='#fff']]:stroke-transparent",
  "[&_.recharts-layer]:outline-hidden",
  "[&_.recharts-polar-grid_[stroke='#ccc']]:stroke-border",
  "[&_.recharts-rectangle.recharts-tooltip-cursor]:fill-muted",
  "[&_.recharts-reference-line_[stroke='#ccc']]:stroke-border",
  "[&_.recharts-sector]:outline-hidden",
  "[&_.recharts-sector[stroke='#fff']]:stroke-card",
  "[&_.recharts-surface]:outline-hidden",
);

export const ChartTooltip = Recharts.Tooltip;

/** What the tooltip shows: the mark's label, then each series' name in
 * the quiet ink with its value in tabular figures, a square of the
 * series' colour beside the name. */
export function ChartTooltipContent({
  active,
  payload,
  label,
  className,
}: {
  active?: boolean | undefined;
  label?: unknown;
  className?: string | undefined;
  payload?: ReadonlyArray<{
    name?: string | number;
    dataKey?: string | number;
    value?: TooltipValueType;
    color?: string;
  }>;
}) {
  const { config } = useChart();
  if (!active || payload === undefined || payload.length === 0) return null;
  return (
    <div
      className={cn(
        "grid min-w-32 gap-1.5 rounded-control border border-border bg-popover px-2.5 py-1.5 text-tiny text-popover-foreground shadow-float",
        className,
      )}
    >
      {label !== undefined && label !== null && label !== "" && (
        <p className="m-0 font-medium">{String(label)}</p>
      )}
      <div className="grid gap-1">
        {payload.map((item, index) => {
          const key = String(item.dataKey ?? item.name ?? "value");
          const named = config[key]?.label ?? item.name ?? key;
          return (
            <div key={index} className="flex items-center gap-2">
              <span
                className="size-2.5 shrink-0 rounded-[2px]"
                style={{ backgroundColor: item.color }}
                aria-hidden="true"
              />
              <span className="flex-1 text-muted-foreground">{named}</span>
              {item.value !== undefined && item.value !== null && (
                <span className="font-medium tabular-nums text-foreground">
                  {typeof item.value === "number"
                    ? item.value.toLocaleString()
                    : String(item.value)}
                </span>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

export const ChartLegend = Recharts.Legend;

/** The legend: a square of each series' colour beside its name, centred
 * under the plot. */
export function ChartLegendContent({
  className,
  payload,
}: ComponentProps<"div"> & {
  payload?: ReadonlyArray<{
    value?: string | number;
    dataKey?: string | number;
    color?: string;
  }>;
}) {
  const { config } = useChart();
  if (payload === undefined || payload.length === 0) return null;
  return (
    <div
      className={cn(
        "flex flex-wrap items-center justify-center gap-x-4 gap-y-1 pt-3",
        className,
      )}
    >
      {payload.map((item, index) => {
        const key = String(item.dataKey ?? item.value ?? "value");
        return (
          <div key={index} className="flex items-center gap-1.5">
            <span
              className="size-2 shrink-0 rounded-[2px]"
              style={{ backgroundColor: item.color }}
              aria-hidden="true"
            />
            {config[key]?.label ?? item.value}
          </div>
        );
      })}
    </div>
  );
}
