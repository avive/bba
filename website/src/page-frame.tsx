// THE ONE FRAME EVERY PAGE STANDS IN. A page's content starts at the same
// left edge and its title at the same height whatever the page, because
// every page is drawn through these parts and none writes a width or a top
// padding of its own.
//
// Two widths from the same left edge: `wide` for bands and tiles,
// `reading` for a page that is read. Spacing follows one scale (4, 8, 12,
// 16, 24, 32, 48, 64 px). The widths and the fading line are in
// `page-frame.css`.

import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

/** The frame's width and side padding, shared by the header and the page
 *  under it, so both start at one left edge. */
export const THE_FRAME = "mx-auto w-full max-w-frame px-4 md:px-8";

export function PageFrame({
  width = "wide",
  className,
  children,
}: {
  width?: "wide" | "reading";
  className?: string;
  children: ReactNode;
}) {
  return (
    <div className={cn(THE_FRAME, "flex flex-col pt-8 pb-12 md:pt-14 md:pb-16")}>
      <div
        className={cn(
          "flex w-full flex-col gap-6",
          width === "reading" && "max-w-reading",
          className,
        )}
      >
        {children}
      </div>
    </div>
  );
}

/** A page's title: one size on every page, with one line under it. */
export function PageTitle({
  line,
  children,
}: {
  line?: ReactNode;
  children: ReactNode;
}) {
  return (
    <header className="flex flex-col gap-3">
      <h1 className={TITLE_TEXT}>{children}</h1>
      {line && (
        <p className="text-body text-pretty text-muted-foreground md:text-standfirst">
          {line}
        </p>
      )}
    </header>
  );
}

/** The headline's size, for a page that draws its title itself. */
export const TITLE_TEXT = "text-hero-small font-bold text-balance md:text-hero";

/** A band's heading on the home page, with one line under it. */
export function BandTitle({
  id,
  line,
  children,
}: {
  id?: string;
  line?: ReactNode;
  children: ReactNode;
}) {
  return (
    <header className="flex max-w-reading flex-col gap-3">
      <h2 id={id} className="text-hero-small font-bold text-balance">
        {children}
      </h2>
      {line && (
        <p className="text-body text-pretty text-muted-foreground md:text-standfirst">
          {line}
        </p>
      )}
    </header>
  );
}

/** A section's heading inside a page, never larger than the page's title. */
export function SectionTitle({
  id,
  className,
  children,
}: {
  id?: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    <h2 id={id} className={cn("text-lead font-bold", className)}>
      {children}
    </h2>
  );
}

/** A panel's ground: the design system's card, at rest on the page. */
export const ON_THE_PAGE = "rounded-card bg-card text-card-foreground shadow-rest";

export function Panel({ className, ...rest }: ComponentProps<"section">) {
  return <section className={cn("flex flex-col", ON_THE_PAGE, className)} {...rest} />;
}

export function FadingLine({ className }: { className?: string }) {
  return <div aria-hidden="true" className={cn("fading-line", className)} />;
}
