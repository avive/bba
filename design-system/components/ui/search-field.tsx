// A SEARCH FIELD: the field with a magnifier at its left, as wide as a field
// and no wider, since a field the panel's whole width reads far too wide.
// A search above a grid of cards is the one it is for. The field is the
// library's
// `Input`, so it keeps the 16px a touch screen needs; the class name sizes
// the box around it.

import { Search } from "lucide-react";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";
import { Input } from "./input";

export function SearchField({
  className,
  ...rest
}: Omit<ComponentProps<"input">, "type">) {
  return (
    <div className={cn("relative w-full max-w-80", className)}>
      <Search
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
      />
      <Input type="search" className="pl-9" {...rest} />
    </div>
  );
}
