// A SIDEBAR OF SECTIONS: a list of names down the left, the chosen one's
// page beside it, the shape a desktop app's settings take, laid out like
// the pro settings screens of desktop apps and websites.
//
// Radix's tabs, vertical: Up and Down walk the list, Home and End jump to
// its ends, and the tablist, the tabs and the panel they control carry the
// ARIA. The browser-tab look in `tabs.tsx` is a different surface, so this
// is a component of its own rather than a variant of that one.
//
// A tab is an icon and a name. The chosen one sits on a quiet grey fill
// with its icon in the text's colour, and a tab that wants the
// person's attention carries a dot at its right end, in the colour that
// means something waits on them.

import * as TabsPrimitive from "@radix-ui/react-tabs";
import type { ComponentProps, ReactNode } from "react";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

export function VerticalTabs({
  className,
  ...rest
}: Omit<ComponentProps<typeof TabsPrimitive.Root>, "orientation">) {
  return (
    <TabsPrimitive.Root
      data-slot="vertical-tabs"
      orientation="vertical"
      className={className}
      {...rest}
    />
  );
}

export function VerticalTabsList({
  className,
  ...rest
}: ComponentProps<typeof TabsPrimitive.List>) {
  return (
    <TabsPrimitive.List
      data-slot="vertical-tabs-list"
      className={cn("flex flex-col gap-0.5", className)}
      {...rest}
    />
  );
}

export function VerticalTabsTrigger({
  hint,
  className,
  ...rest
}: ComponentProps<typeof TabsPrimitive.Trigger> & {
  /** The section's mark, drawn left of its name. */
  icon?: ReactNode;
  /** Something in the section waits on the person. */
  wantsAttention?: boolean;
  /** What the dot says to a reader who cannot see it. */
  attentionLabel?: string;
  /** What the section holds, said on a hover or a focus: every title has
   *  a tooltip. */
  hint?: string;
}) {
  if (!hint) return <TheSection className={className} {...rest} />;
  // ON A WRAPPER, NEVER ON THE SECTION'S TAB: a tooltip trigger's
  // `data-state` would replace the tab's "active" (see `tabs.tsx`). The
  // caller's class sizes the wrapper, which is what stands in the list,
  // and the tab fills it.
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className={cn("flex w-full min-w-0", className)}>
          <TheSection {...rest} />
        </span>
      </TooltipTrigger>
      <TooltipContent side="right">{hint}</TooltipContent>
    </Tooltip>
  );
}

function TheSection({
  className,
  icon,
  wantsAttention = false,
  attentionLabel,
  children,
  ...rest
}: ComponentProps<typeof TabsPrimitive.Trigger> & {
  icon?: ReactNode;
  wantsAttention?: boolean;
  attentionLabel?: string;
}) {
  return (
    <TabsPrimitive.Trigger
      data-slot="vertical-tabs-trigger"
      className={cn(
        "group flex w-full min-w-0 items-center gap-2.5 rounded-control px-2.5 py-1.5",
        "cursor-pointer border-0 bg-transparent text-left outline-none",
        "text-body leading-snug text-foreground",
        "transition-[background-color,color] duration-150",
        "hover:bg-accent",
        "data-[state=active]:bg-accent",
        "focus-visible:ring-[3px] focus-visible:ring-ring",
        "[&_svg]:size-4 [&_svg]:shrink-0 [&_svg]:text-muted-foreground",
        "data-[state=active]:[&_svg]:text-foreground",
        className,
      )}
      {...rest}
    >
      {icon}
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {wantsAttention && (
        <span
          role="img"
          aria-label={attentionLabel}
          className="size-2 shrink-0 rounded-full bg-asking"
        />
      )}
    </TabsPrimitive.Trigger>
  );
}

/** The look of a row of the list that is not a section, a link or an
 *  action, drawn as a section's row. The border and fill are cleared as a
 *  section's are, since the base style gives every bare button both. */
const A_ROW_THAT_IS_NO_SECTION = [
  "group flex w-full min-w-0 items-center gap-2.5 rounded-control px-2.5 py-1.5",
  "cursor-pointer border-0 bg-transparent text-left no-underline outline-none",
  "text-body leading-snug text-foreground",
  "transition-[background-color,color] duration-150",
  "hover:bg-accent",
  "focus-visible:ring-[3px] focus-visible:ring-ring",
  "[&_svg]:size-4 [&_svg]:shrink-0 [&_svg]:text-muted-foreground",
];

/** A row of the list that is not a section: a link that opens a page
 *  outside the app in a browser tab of its own, with the external mark at
 *  its right end. */
export function VerticalTabsLink({
  className,
  icon,
  external,
  children,
  ...rest
}: ComponentProps<"a"> & {
  /** The row's mark, drawn left of its name. */
  icon?: ReactNode;
  /** The mark that says the link leaves the app, drawn at its right end. */
  external: ReactNode;
}) {
  return (
    <a
      data-slot="vertical-tabs-link"
      target="_blank"
      rel="noopener noreferrer"
      className={cn(A_ROW_THAT_IS_NO_SECTION, className)}
      {...rest}
    >
      {icon}
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {external}
    </a>
  );
}

/** A row of the list that is not a section and leaves nothing: a button
 *  that does something in the app, such as opening another dialog. */
export function VerticalTabsAction({
  className,
  icon,
  hint,
  children,
  ...rest
}: ComponentProps<"button"> & {
  /** The row's mark, drawn left of its name. */
  icon?: ReactNode;
  /** What the button does, in one sentence, shown on a hover or a
   *  focus. */
  hint?: string;
}) {
  const drawn = (
    <button
      type="button"
      data-slot="vertical-tabs-action"
      className={cn(A_ROW_THAT_IS_NO_SECTION, className)}
      {...rest}
    >
      {icon}
      <span className="min-w-0 flex-1 truncate">{children}</span>
    </button>
  );
  if (!hint) return drawn;
  return (
    <Tooltip>
      <TooltipTrigger asChild>{drawn}</TooltipTrigger>
      <TooltipContent side="right">{hint}</TooltipContent>
    </Tooltip>
  );
}

export function VerticalTabsContent({
  className,
  ...rest
}: ComponentProps<typeof TabsPrimitive.Content>) {
  return (
    <TabsPrimitive.Content
      data-slot="vertical-tabs-content"
      // A SECTION NOT CHOSEN TAKES NO ROOM. Radix marks it `hidden`, and a
      // display class the caller gives it (a flex column, say) beats the
      // attribute's own display, so the empty panel would still stand in
      // the layout and push the chosen one down by its gap.
      className={cn("outline-none", className, "data-[state=inactive]:hidden")}
      {...rest}
    />
  );
}
