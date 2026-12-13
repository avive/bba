// A BOX TO TICK on one of a question's options, inside the option's own
// button: an empty square, or the square with its tick once the option is
// picked. Drawn in the done green both ways, so the options read as choices
// waiting to be made on any ground the question stands on. The button
// carries the pressed state the accessibility tree reads; the box only says
// "ticked" when it is.

import { Square, SquareCheck } from "lucide-react";

export function TickBox({ ticked }: { ticked: boolean }) {
  return ticked ? (
    <SquareCheck aria-label="ticked" className="text-done" />
  ) : (
    <Square aria-hidden="true" className="text-done" />
  );
}
