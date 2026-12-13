// A COMPLETION LIST: the rows a text box offers while the person types,
// standing beside the box and never taking its focus.
//
// WHY NOT A DROPDOWN MENU. Every Radix menu takes the focus when it opens,
// which is right for a menu behind a button and wrong for a list that
// completes what someone is typing: their caret and their words stay in the
// box, and the row under the highlight is named to a screen reader through
// the box's `aria-activedescendant` instead. That is ARIA's combobox, and
// this is its list half. The box is the caller's; `completionOptionId`
// gives it the ids to point at.
//
// What is the component's: the look (the popover's ground, the float
// shadow, the menu's own highlight), the named groups with their headings
// held in sight while the list scrolls, the highlighted row kept in view,
// a pointer that moves the highlight only when it really moves, and a
// pointer press that never takes the focus from the box.

import {
  type ReactNode,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
  useEffect,
  useRef,
  useState,
} from "react";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

/* eslint-disable react-refresh/only-export-components -- the id rule is a
   plain function the text box needs, so the box and the list can never
   disagree about which row is which. */

/** One row the list offers. */
export interface CompletionOption {
  /** What tells this row from the others, for React. */
  key: string;
  /** The heading it is listed under. Rows of one group stand together, and
   *  a list with no groups is one run of rows. */
  group?: string | undefined;
  /** A small picture beside the row, drawn at the row's text colour. */
  icon?: ReactNode;
  /** The row's own name. */
  label: ReactNode;
  /** The line beside the name, quieter. */
  detail?: ReactNode;
  /** The whole of `detail` as plain words, said in a tooltip when the line
   *  beside the name is too long to show it. */
  hint?: string | undefined;
}

/** The id one row carries, which the text box names in its
 *  `aria-activedescendant` while that row is under the highlight. */
export function completionOptionId(listId: string, index: number): string {
  return `${listId}-option-${index}`;
}

/** The rows in runs, one run per group as they stand, so a heading is drawn
 *  where each run begins and nowhere else. */
function inRuns(options: readonly CompletionOption[]): {
  group: string | undefined;
  rows: { option: CompletionOption; index: number }[];
}[] {
  const runs: {
    group: string | undefined;
    rows: { option: CompletionOption; index: number }[];
  }[] = [];
  options.forEach((option, index) => {
    const last = runs.at(-1);
    if (last !== undefined && last.group === option.group) {
      last.rows.push({ option, index });
    } else {
      runs.push({ group: option.group, rows: [{ option, index }] });
    }
  });
  return runs;
}

/** ONE ROW. Its description is cut to one line, and WHEN IT IS CUT, resting
 *  the pointer on the row says the rest in a tooltip, the full
 *  description that was cropped. A description that fits is not said twice, so the tooltip
 *  opens only when the line really is clipped, measured at the moment it
 *  would open. */
function Row({
  option,
  id,
  highlighted,
  shown,
  onPointerMove,
  onChoose,
}: {
  option: CompletionOption;
  id: string;
  highlighted: boolean;
  shown: RefObject<HTMLDivElement | null>;
  onPointerMove: (event: ReactPointerEvent) => void;
  onChoose: () => void;
}) {
  const detail = useRef<HTMLSpanElement | null>(null);
  const [tipping, setTipping] = useState(false);
  const clipped = () =>
    detail.current !== null &&
    detail.current.scrollWidth > detail.current.clientWidth;
  const row = (
    <div
      id={id}
      role="option"
      aria-selected={highlighted}
      data-highlighted={highlighted || undefined}
      ref={highlighted ? shown : null}
      onPointerMove={onPointerMove}
      onClick={onChoose}
      className={cn(
        "group flex min-h-8 items-center gap-2.5 px-2.5 py-1.5 scroll-mt-8",
        "rounded-control cursor-pointer select-none text-small",
        "transition-colors duration-(--quick)",
        "data-[highlighted]:bg-primary data-[highlighted]:text-primary-foreground",
      )}
    >
      {option.icon !== undefined && (
        <span
          aria-hidden="true"
          className={cn(
            "flex shrink-0 items-center text-muted-foreground",
            "group-data-[highlighted]:text-primary-foreground",
            "[&_svg]:size-4",
          )}
        >
          {option.icon}
        </span>
      )}
      <span className="w-36 shrink-0 truncate font-medium">{option.label}</span>
      {option.detail !== undefined && (
        <span
          ref={detail}
          className={cn(
            "min-w-0 flex-1 truncate text-muted-foreground",
            "group-data-[highlighted]:text-primary-foreground/85",
          )}
        >
          {option.detail}
        </span>
      )}
    </div>
  );
  if (option.hint === undefined) return row;
  return (
    <Tooltip
      open={tipping}
      onOpenChange={(open) => setTipping(open && clipped())}
    >
      <TooltipTrigger asChild>{row}</TooltipTrigger>
      <TooltipContent side="right" align="start">
        {option.hint}
      </TooltipContent>
    </Tooltip>
  );
}

export function CompletionList({
  id,
  label,
  options,
  highlighted,
  onChoose,
  onHighlight,
  empty,
  className,
}: {
  /** The list's id, which the text box names in `aria-controls`. */
  id: string;
  /** What the list is, to a screen reader. */
  label: string;
  options: readonly CompletionOption[];
  /** The row under the highlight, by its place in `options`. */
  highlighted: number;
  /** A row was chosen by a tap. The keys are the text box's to read. */
  onChoose: (index: number) => void;
  /** The pointer came to rest on a row. */
  onHighlight?: ((index: number) => void) | undefined;
  /** What the list says when nothing answers. */
  empty?: ReactNode;
  /** Where the list stands; the caller places it. */
  className?: string | undefined;
}) {
  const shown = useRef<HTMLDivElement | null>(null);
  // THE ROW UNDER THE HIGHLIGHT IS ALWAYS IN SIGHT: the arrow keys walk
  // past the rows the list has room for, and a highlight nobody can see
  // is no highlight. The rows keep a margin the height of a heading, so a
  // row scrolled up to is never left under its group's sticky heading.
  // Keyed on which rows are offered rather than on the array itself, which
  // is new on every render: a reply streaming into the chat renders the
  // list many times a second, and a list the person had scrolled by the
  // wheel must not snap back each time.
  const offered = options.map((option) => option.key).join("\n");
  useEffect(() => {
    shown.current?.scrollIntoView({ block: "nearest" });
  }, [highlighted, offered]);

  // THE POINTER MOVES THE HIGHLIGHT ONLY WHEN IT MOVES. A list scrolled by
  // the arrow keys slides its rows under a pointer that is standing still,
  // and a browser may report that as the pointer arriving on a new row;
  // taking it would snatch the highlight back from the keys. A move that
  // did not change where the pointer is on the screen is not a move.
  const pointerWas = useRef<{ x: number; y: number } | null>(null);
  const moved = (event: ReactPointerEvent, index: number) => {
    const was = pointerWas.current;
    pointerWas.current = { x: event.screenX, y: event.screenY };
    if (was !== null && was.x === event.screenX && was.y === event.screenY)
      return;
    if (index !== highlighted) onHighlight?.(index);
  };

  return (
    <div
      data-slot="completion-list"
      className={cn(
        "flex flex-col overflow-hidden",
        "rounded-card border border-border bg-popover text-popover-foreground shadow-float",
        // IT RISES INTO PLACE, briefly, and not at all for a person who
        // asked their computer for less motion.
        "transition-[opacity,translate] duration-(--settle) ease-bba",
        "starting:opacity-0 starting:translate-y-1 motion-reduce:transition-none",
        className,
      )}
      // A press anywhere on the list is the list's: the text box keeps the
      // focus and the caret, so choosing a row never takes the person's
      // place in their own words.
      onMouseDown={(event) => event.preventDefault()}
    >
      <div
        id={id}
        role="listbox"
        aria-label={label}
        className="max-h-72 overflow-y-auto overscroll-contain px-1.5 pb-1.5"
      >
        {inRuns(options).map((run, which) => {
          const headingId =
            run.group === undefined ? undefined : `${id}-group-${which}`;
          return (
            <div
              key={`${run.group ?? ""}${which}`}
              role={run.group === undefined ? undefined : "group"}
              aria-labelledby={headingId}
              className={run.group === undefined ? "pt-1.5" : undefined}
            >
              {run.group !== undefined && (
                // THE HEADING STICKS, so the group a row belongs to reads
                // however far the list was scrolled.
                <div
                  id={headingId}
                  className={cn(
                    "sticky top-0 z-10 -mx-1.5 bg-popover px-4.5 pt-2.5 pb-1",
                    "text-tiny font-medium tracking-wide text-muted-foreground uppercase",
                  )}
                >
                  {run.group}
                </div>
              )}
              {run.rows.map(({ option, index }) => (
                <Row
                  key={option.key}
                  option={option}
                  id={completionOptionId(id, index)}
                  highlighted={index === highlighted}
                  shown={shown}
                  onPointerMove={(event) => moved(event, index)}
                  onChoose={() => onChoose(index)}
                />
              ))}
            </div>
          );
        })}
        {options.length === 0 && empty !== undefined && (
          <p className="m-0 px-2.5 pt-2.5 pb-1 text-small text-muted-foreground">
            {empty}
          </p>
        )}
      </div>
    </div>
  );
}
