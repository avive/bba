import { Terminal, ink as c } from "./terminal";
import { smooth } from "./timeline";

// One beam travels down the public thread, folds into an envelope at
// Pip's reply and lands on the lock on Nova's screen.
export function envelope(t: Terminal, age: number) {
  const { ctx } = t;
  const enter = smooth((age + 16) / 11);
  const exit = smooth((age - 1) / 10);
  const k = 0.1 + enter * 1.3 - exit * 1.3;
  const x = 82 + 98 * enter - 149 * exit;
  const y = 179 - 40 * enter - 53 * exit;
  ctx.save();
  ctx.globalAlpha = 0.84 * (enter - exit);
  t.block(0, 65, 360, 149, c.black);
  ctx.globalAlpha = 1;
  ctx.translate(Math.round(x), Math.round(y));
  ctx.scale(k, k);
  const open = smooth((age + 14) / 9);
  for (let i = 0; i < 20; i++) {
    const r = 38 + ((age * 3 + i * 13 + 120) % 54);
    const a = (i * Math.PI) / 10;
    t.line(
      Math.cos(a) * r,
      Math.sin(a) * r * 0.62,
      Math.cos(a) * (r + 7),
      Math.sin(a) * (r + 7) * 0.62,
      i % 2 ? c.teal : c.violet,
    );
  }
  t.block(-36, -17, 72, 41, c.blue);
  t.window(-36, -17, 72, 41, c.cyan);
  t.line(-35, 23, 0, -6, c.teal, 2);
  t.line(0, -6, 34, 23, c.teal, 2);
  for (let j = -33; j <= 33; j++) {
    const height = Math.round((1 - Math.abs(j) / 33) * (open - 0.5) * 42);
    t.block(j, -13, 1, height, c.cyan);
    t.block(j, -14 + height, 1, 2, c.white);
  }
  if (age >= -6) {
    t.block(-9, -5, 19, 18, c.black);
    lock(t, -6, -3);
  }
  ctx.restore();
}

export function lock(t: Terminal, x: number, y: number) {
  t.block(x + 2, y, 8, 9, c.mint);
  t.block(x + 4, y + 2, 4, 5, c.black);
  t.block(x, y + 6, 12, 8, c.mint);
  t.block(x + 5, y + 8, 2, 4, c.black);
}

// A wheel becomes an iris onto the ride. Keep the radius on the same
// raster as the wheel and vary the leading edge by whole scanlines.
export function wheel(t: Terminal, age: number, draw: () => void) {
  const { ctx } = t;
  const r = Math.round(22 + 290 * smooth((age + 9) / 23) ** 1.8);
  ctx.save();
  ctx.beginPath();
  for (let i = -r; i <= r; i++) {
    const dx = Math.round(Math.sqrt(r * r - i * i));
    ctx.rect(119 - dx, 163 + i, 2 * dx + 1, 1);
    t.block(119 + dx, 163 + i, 2, 1, c.cyan);
    t.block(117 - dx, 163 + i, 2, 1, c.cyan);
    t.block(123 + dx, 163 + i, 1, 1, c.pink);
    t.block(114 - dx, 163 + i, 1, 1, c.pink);
  }
  ctx.clip();
  draw();
  ctx.restore();
}

// 1980s BBS wipe. A bank of offset text columns closes on the same sunset.
export function blinds(t: Terminal, age: number, draw: () => void) {
  const { ctx } = t;
  ctx.save();
  ctx.beginPath();
  for (let x = 0; x < 360; x += 8) {
    const rise = smooth((age + 16 - Math.abs(180 - x) / 29) / 10);
    const top = Math.round(270 * (1 - rise));
    ctx.rect(x, top, 8, 270 - top);
    if (top > 0) t.block(x, top - 2, 8, 2, c.pink);
  }
  ctx.clip();
  t.block(0, 0, 360, 270, c.black);
  draw();
  ctx.restore();
}

export function avatar(t: Terminal, x: number, y: number, color: string, age: number) {
  t.block(x + 7, y, 2, 4, color);
  t.block(x + 6, y - 1, 4, 2, c.white);
  t.block(x, y + 4, 16, 10, color);
  t.block(x - 2, y + 7, 20, 4, color);
  t.block(x + 2, y + 6, 12, 6, c.black);
  const blink = age % 71 > 66;
  for (const eye of [x + 4, x + 10]) t.block(eye, y + 8, 2, blink ? 1 : 3, c.white);
  t.block(x + 4, y + 15, 8, 1, color);
}
