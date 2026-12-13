// ROWS UNDER A HEADING: what a settings page is made of, each section a
// real section and not just a title, laid out the way a pro settings
// screen is.
//
// After shadcn's item. `ItemSection` is one headed part of a page: its
// `ItemSectionTitle`, then an `ItemGroup` of rows, no box around them. An
// `Item` is one row: `ItemContent` on the left holds `ItemTitle` over
// `ItemDescription`, and `ItemActions` on the right holds the control or
// the value. On a narrow page the right side drops under the words rather
// than squeezing them.
//
// THE LINES SPLIT SECTIONS, NOT ROWS: a line stands
// between every two sections of a tab and none above the first. The rows
// of a short section are split by their spacing alone; a section that is a
// list of like things, the devices or the invites, passes `lined` to its
// group and gets a line between its rows.

import type { ComponentProps, ReactNode } from "react";
import { HoverHint } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

export function ItemSection({ className, ...rest }: ComponentProps<"section">) {
  return (
    <section
      data-slot="item-section"
      className={cn(
        "flex flex-col gap-1",
        "[[data-slot=item-section]+&]:border-t [[data-slot=item-section]+&]:border-border [[data-slot=item-section]+&]:pt-8",
        // NO LINE UNDER A TITLE: a section right after one that holds only
        // its title, as a tab's title does, follows it with no line.
        "[[data-slot=item-section]:not(:has(>:not([data-slot=item-section-title])))+&]:border-t-0 [[data-slot=item-section]:not(:has(>:not([data-slot=item-section-title])))+&]:pt-0",
        className,
      )}
      {...rest}
    />
  );
}

export function ItemSectionTitle({
  className,
  hint,
  children,
  ...rest
}: ComponentProps<"h3"> & {
  /** What the section holds, said on a hover or a focus: every title has
   *  a tooltip. */
  hint?: string;
}) {
  return (
    <h3
      data-slot="item-section-title"
      className={cn(
        "m-0 text-lead font-semibold normal-case leading-snug tracking-normal text-foreground",
        className,
      )}
      {...rest}
    >
      {hint ? <HoverHint hint={hint}>{children}</HoverHint> : children}
    </h3>
  );
}

/** A line under a section's title, before its rows, when the section as a
 *  whole needs saying. */
export function ItemSectionLead({ className, ...rest }: ComponentProps<"p">) {
  return (
    <p
      data-slot="item-section-lead"
      className={cn(
        "m-0 text-small leading-snug text-muted-foreground",
        className,
      )}
      {...rest}
    />
  );
}

export function ItemGroup({
  className,
  lined = false,
  ...rest
}: ComponentProps<"div"> & {
  /** A list of like things, such as the devices: a line between rows. */
  lined?: boolean;
}) {
  return (
    <div
      role="list"
      data-slot="item-group"
      className={cn(
        "flex flex-col",
        lined && "divide-y divide-border",
        className,
      )}
      {...rest}
    />
  );
}

export function Item({ className, ...rest }: ComponentProps<"div">) {
  return (
    <div
      role="listitem"
      data-slot="item"
      className={cn(
        "flex min-h-14 flex-wrap items-center gap-x-6 gap-y-2 py-3",
        className,
      )}
      {...rest}
    />
  );
}

export function ItemContent({ className, ...rest }: ComponentProps<"div">) {
  return (
    <div
      data-slot="item-content"
      className={cn("flex min-w-0 flex-1 basis-60 flex-col gap-0.5", className)}
      {...rest}
    />
  );
}

export function ItemTitle({ className, ...rest }: ComponentProps<"div">) {
  return (
    <div
      data-slot="item-title"
      className={cn(
        "flex items-center gap-2 text-body leading-snug text-foreground",
        className,
      )}
      {...rest}
    />
  );
}

/** What a row says under its name: one line, or bullets where it says
 *  more than one thing, so no line of a row carries two sentences. */
export function ItemSays({ says }: { says: string | readonly string[] }) {
  if (typeof says === "string")
    return <ItemDescription>{says}</ItemDescription>;
  if (says.length === 1) return <ItemDescription>{says[0]}</ItemDescription>;
  return <ItemBullets points={says} />;
}

export function ItemDescription({ className, ...rest }: ComponentProps<"p">) {
  return (
    <p
      data-slot="item-description"
      className={cn(
        "m-0 text-small leading-snug text-muted-foreground [overflow-wrap:anywhere]",
        className,
      )}
      {...rest}
    />
  );
}

/** A row's description as short points, one idea each, in place of a
 *  paragraph that would run long, since bullets are easier to read than
 *  long paragraphs. The same type and colour as
 *  `ItemDescription`, so a row reads the same either way; also for a
 *  callout's body and a section's lead. ONE POINT IS NO LIST: it is the
 *  row's text, with no bullet. */
export function ItemBullets({
  points,
  className,
}: {
  points: readonly ReactNode[];
  className?: string;
}) {
  if (points.length === 1) {
    return <ItemDescription className={className}>{points[0]}</ItemDescription>;
  }
  return (
    <ul
      data-slot="item-bullets"
      className={cn(
        "m-0 flex list-disc flex-col gap-0.5 pl-4 text-small leading-snug text-muted-foreground [overflow-wrap:anywhere]",
        className,
      )}
    >
      {/* AN IMPORTANT LINE'S BULLET IS ORANGE TOO. */}
      {points.map((point, at) => (
        <li
          key={at}
          className="[&:has([data-slot=item-important])]:marker:text-asking"
        >
          {point}
        </li>
      ))}
    </ul>
  );
}

/** A LINE THAT ASKS THE USER TO ACT, bold and orange inside a row's text or
 *  bullets: a payment due, a line saying to pay now. */
export function ItemImportant({ className, ...rest }: ComponentProps<"span">) {
  return (
    <span
      data-slot="item-important"
      className={cn("font-semibold text-asking", className)}
      {...rest}
    />
  );
}

export function ItemActions({ className, ...rest }: ComponentProps<"div">) {
  return (
    <div
      data-slot="item-actions"
      className={cn("flex shrink-0 flex-wrap items-center gap-2", className)}
      {...rest}
    />
  );
}

/** A value shown on the right of a row, set in the code face: a version, an
 *  id, anything read exactly as written. */
export function ItemValue({ className, ...rest }: ComponentProps<"code">) {
  return (
    <code
      data-slot="item-value"
      className={cn(
        "rounded-control bg-accent px-2 py-1 font-mono text-small text-foreground",
        className,
      )}
      {...rest}
    />
  );
}
