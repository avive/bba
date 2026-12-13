// A TOAST, the one way a screen says a passing confirmation or a passing
// warning. sonner's own calls, with one rule added: the same line said
// again within a moment is said once, so a double press or a repeated copy
// never stacks two identical toasts. The toaster itself is
// `components/ui/toaster.tsx`.

import { toast as sonner } from "sonner";

/** How long a line said once is not said again, in milliseconds. */
const A_REPEAT_IS_DROPPED_WITHIN_MS = 3_000;

/** When each recent line was said. */
const said = new Map<string, number>();

/** Whether this line may be said now, remembering that it was. */
function sayable(line: string, now: number): boolean {
  for (const [held, at] of said) {
    if (now - at > A_REPEAT_IS_DROPPED_WITHIN_MS) said.delete(held);
  }
  if (said.has(line)) return false;
  said.set(line, now);
  return true;
}

type Options = Parameters<typeof sonner.success>[1];

/** A state's colour for a toast that follows something under way: the
 *  asking wash (orange) while it runs, the done wash (green) once it
 *  finished, each laid over the popover's colour so the toast stays
 *  opaque. The `!` puts it over the toaster's own popover background. */
const TONES = {
  underway: "bg-asking-wash-on-popover!",
  done: "bg-done-wash-on-popover!",
} as const;
type Tone = keyof typeof TONES;

function once(say: typeof sonner.success) {
  return (line: string, options?: Options) => {
    const key = `${line}::${String(options?.description ?? "")}`;
    if (!sayable(key, Date.now())) return undefined;
    return say(line, options);
  };
}

export const toast = {
  success: once(sonner.success),
  info: once(sonner.info),
  message: once(sonner.message),
  /** Something the person asked for did not happen, and why. */
  error: once(sonner.error),
  /** A toast that stays while something is on its way; its id is handed
   *  to `succeeded` or `failed`, which turn it into the outcome in place. */
  pending: (line: string, tone?: Tone) =>
    sonner.loading(line, { className: tone ? TONES[tone] : "" }),
  /** The pending toast becomes a confirmation, where it stands, its tone
   *  replacing the pending one's. */
  succeeded: (id: string | number, line: string, tone?: Tone) =>
    sonner.success(line, { id, className: tone ? TONES[tone] : "" }),
  /** The pending toast becomes a failure, where it stands, in the plain
   *  toast's colour. */
  failed: (id: string | number, line: string) =>
    sonner.error(line, { id, className: "" }),
  /** The pending toast becomes a plain note, where it stands: the thing
   *  waited for has not happened yet and nothing went wrong. */
  settled: (id: string | number, line: string) =>
    sonner.info(line, { id, className: "" }),
};
