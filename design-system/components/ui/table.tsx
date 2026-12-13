// A TABLE: rows of the same shape, read down a column.
//
// shadcn's table, wearing the design system's tokens. It scrolls inside
// its own box
// rather than widening the page, its rules are the hairline `--border`,
// and a column of numbers aligns on tabular figures where a cell asks for
// them. The parts are the table's own elements so a page in the design
// system's vocabulary maps `table`, `thead`, `tbody`, `tr`, `th` and `td`
// straight onto them.

import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export function Table({ className, ...rest }: ComponentProps<"table">) {
  return (
    <div
      data-slot="table-container"
      className="relative w-full overflow-x-auto"
    >
      <table
        data-slot="table"
        className={cn(
          "w-full caption-bottom border-collapse text-small leading-snug",
          className,
        )}
        {...rest}
      />
    </div>
  );
}

export function TableHeader({ className, ...rest }: ComponentProps<"thead">) {
  return (
    <thead
      data-slot="table-header"
      className={cn("[&_tr]:border-b [&_tr]:border-border", className)}
      {...rest}
    />
  );
}

export function TableBody({ className, ...rest }: ComponentProps<"tbody">) {
  return (
    <tbody
      data-slot="table-body"
      className={cn("[&_tr:last-child]:border-0", className)}
      {...rest}
    />
  );
}

export function TableRow({ className, ...rest }: ComponentProps<"tr">) {
  return (
    <tr
      data-slot="table-row"
      className={cn(
        "border-b border-border transition-colors hover:bg-muted/50",
        className,
      )}
      {...rest}
    />
  );
}

export function TableHead({ className, ...rest }: ComponentProps<"th">) {
  return (
    <th
      data-slot="table-head"
      className={cn(
        "h-9 border-0 px-2 text-left align-middle font-medium whitespace-nowrap text-muted-foreground",
        className,
      )}
      {...rest}
    />
  );
}

export function TableCell({ className, ...rest }: ComponentProps<"td">) {
  return (
    <td
      data-slot="table-cell"
      className={cn("border-0 p-2 align-top text-foreground", className)}
      {...rest}
    />
  );
}
