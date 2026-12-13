import { type ClassValue, clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

/**
 * THE MERGER IS TOLD THE DESIGN SYSTEM'S TYPE SCALE, because it cannot
 * guess it.
 *
 * tailwind-merge decides which group a class belongs to by its suffix, and
 * for `text-*` it reads a T-SHIRT SIZE as a font size (`xs`, `sm`, `md`,
 * `lg`, `xl`) and treats everything else as a COLOUR. This scale is
 * named for what the text is rather than how big it is (tiny, small, body,
 * lead, title, display; see `design/tokens.css`), so without this every one
 * of those lands in the colour group.
 *
 * A colour group holds one winner, and the size class comes last, so the
 * size DELETES THE COLOUR on every component that sets both: a rendered
 * `<Button look="quiet" size="small">` keeps `text-small` and loses
 * `text-muted-foreground` outright, so a destructive word shows in ink
 * rather than red, or a recommended option in dark ink on system blue
 * rather than white. The `bg-*` half survives, so a test asserting
 * `bg-primary` passes the whole time.
 *
 * Declaring the scale here moves those sizes into the font-size group, where
 * a size and a colour stop being rivals. It is one place because `cn` is
 * the one place every component's classes are merged, so it also names the
 * larger sizes a public site layers on top (standfirst, headline, hero,
 * wordmark), which reach the same components. A size missing here is a
 * colour to the merger: a pill passed `text-micro` would lose both its size
 * and its white text on a solid tone.
 */
const merge = extendTailwindMerge({
  extend: {
    theme: {
      text: [
        "micro",
        "tiny",
        "small",
        "body",
        "lead",
        "subhead",
        "field-touch",
        "title",
        "display",
        "masthead",
        "standfirst",
        "headline",
        "hero-small",
        "hero",
        "wordmark-small",
        "wordmark",
      ],
    },
  },
});

/**
 * Join class names, with the later one winning when two set the same
 * thing. It is what lets a component carry sensible classes and a caller
 * override one of them without a specificity fight.
 *
 * The name is shadcn's, because every component copied from
 * ui.shadcn.com imports it by this name and this path.
 */
export function cn(...inputs: ClassValue[]): string {
  return merge(clsx(inputs));
}
