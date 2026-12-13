// WHAT A SCREEN SHOWS WHILE IT READS: placeholders, grey shapes standing
// where the content will stand, so nothing jumps when it lands, in place of
// a line of text the whole page then replaced.
//
// ONLY WHEN THE READ IS SLOW ENOUGH TO BE SEEN. A machine that answers in a
// blink shows nothing first: shapes that flashed for a few milliseconds
// would be the jump they exist to remove.

import { type ReactNode, useEffect, useState } from "react";
import { cn } from "@/lib/utils";

/** How long a read may take before its shapes show, in milliseconds: under
 *  it a wait is not felt as a wait. */
const A_BLINK = 300;

/** One grey shape, pulsing softly, still for a person who asked for less
 *  motion. Its size and corners are the caller's. */
export function Skeleton({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={cn(
        "animate-pulse rounded-control bg-foreground/10 motion-reduce:animate-none",
        className,
      )}
    />
  );
}

/** A screen's reading state: `says` for a screen reader from the first
 *  moment, and the shapes given as children once the read has lasted longer
 *  than a blink. */
export function Loading({
  says,
  className,
  children,
}: {
  says: string;
  className?: string;
  children: ReactNode;
}) {
  const [late, setLate] = useState(false);
  useEffect(() => {
    const waited = window.setTimeout(() => setLate(true), A_BLINK);
    return () => window.clearTimeout(waited);
  }, []);
  return (
    <div role="status" className={className}>
      <span className="sr-only">{says}</span>
      {late && children}
    </div>
  );
}
