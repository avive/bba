// THE DESIGN SYSTEM'S DURATIONS AND CURVE, READ WHERE AN ELEMENT STANDS, for
// motion written in script (`element.animate`), so it moves with the tokens
// in `design/tokens.css` and writes no length of its own.
//
// A DURATION IS READ WITH ITS UNIT. The built stylesheet writes a token the
// shortest way, so `1000ms` in the tokens file arrives here as `1s` and
// `260ms` as `.26s`; read as a bare number of milliseconds, every motion
// would last a thousandth of its length and nobody could see one.

export type Motion = {
  /** The app's one curve. */
  ease: string;
  /** Each in milliseconds. */
  quick: number;
  settle: number;
  glide: number;
  arrive: number;
  leave: number;
};

export function motionOf(box: Element): Motion {
  const style = getComputedStyle(box);
  const ms = (token: string, otherwise: number) => {
    const written = style.getPropertyValue(token).trim();
    const read = Number.parseFloat(written);
    if (!Number.isFinite(read)) return otherwise;
    return written.endsWith("ms") || !written.endsWith("s")
      ? read
      : read * 1000;
  };
  return {
    ease: style.getPropertyValue("--ease").trim() || "ease-out",
    quick: ms("--quick", 120),
    settle: ms("--settle", 160),
    glide: ms("--glide", 260),
    arrive: ms("--arrive", 1000),
    leave: ms("--leave", 800),
  };
}
