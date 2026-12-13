import { Terminal, ink as c } from "./terminal";
import { smooth } from "./timeline";
import { Screen, cellW, cellH, colors } from "./vga";

// Close a CP437 envelope over the conversation. The seam descends
// one cell at a time, then the lock snaps into place.
export function envelope(t: Terminal, age: number, zoom: number) {
  const enter = smooth((age + 16) / 11);
  const exit = smooth((age - 1) / 10);
  const width = Math.round((enter - exit) * 10);
  if (!width) return;
  const s = new Screen();
  const x = Math.round(32 + 8 * enter + 7 * exit);
  const y = Math.round(16 - 4 * enter - 2 * exit);
  const h = Math.max(1, Math.round(width / 4));
  if (width === 1) {
    s.write(x - 1, y, "▄▄", 11);
    s.draw(t, zoom);
    return;
  }
  const clear = Math.round((age < 0 ? 4 : 3) * (enter - exit));
  for (let j = -clear; j <= clear; j++) s.write(20, 12 + j, " ".repeat(40), 0);
  for (let j = -h; j <= h; j++) s.write(x - width, y + j, " ".repeat(width * 2), 15, 1);
  s.box(x - width, y - h, width * 2, h * 2 + 1, 11);
  if (width >= 4) {
    const depth = Math.round(smooth((age + 14) / 8) * h * 1.5);
    for (let i = 1; i < width; i++) {
      const tip = Math.min(h * 2 - 1, 1 + Math.floor((i * depth) / width));
      for (let j = 1; j <= tip; j++) {
        const mark = j === tip ? "▀" : "█";
        s.write(x - width + i, y - h + j, mark, 11, 1);
        s.write(x + width - i - 1, y - h + j, mark, 11, 1);
      }
    }
    if (age >= -6 && h >= 2) {
      s.write(x - 2, y - 1, "▐▀▀▌", 14, 1);
      s.write(x - 3, y, "██▌▐██", 14, 1);
      s.write(x - 3, y + 1, "▀▀▀▀▀▀", 14, 1);
    }
  }
  s.draw(t, zoom);
}

// Each transition advances by whole cells. The origin is the front
// hub of the road bike in the Marketplace close-up.
export function wheel(t: Terminal, age: number, draw: () => void) {
  const { ctx } = t;
  const r = 17 + 300 * smooth((age + 9) / 23) ** 1.8;
  const rim = new Screen();
  ctx.save();
  ctx.beginPath();
  for (let row = 0; row < 25; row++) {
    const dy = (row + 0.5) * cellH - 156.6;
    if (Math.abs(dy) > r) continue;
    const offset = Math.sqrt(r * r - dy * dy);
    const x1 = Math.round((130.5 - offset) / cellW);
    const x2 = Math.round((130.5 + offset) / cellW);
    ctx.rect(x1 * cellW, row * cellH, (x2 - x1) * cellW, cellH);
    if (x1 > 0) rim.write(x1 - 1, row, "▐", 11);
    if (x2 < 80) rim.write(x2, row, "▌", 11);
  }
  ctx.clip();
  t.block(0, 0, 360, 270, colors[0]);
  draw();
  ctx.restore();
  rim.draw(t);
}

export function blinds(t: Terminal, age: number, draw: () => void) {
  const { ctx } = t;
  const edge = new Screen();
  ctx.save();
  ctx.beginPath();
  for (let x = 0; x < 80; x += 2) {
    const rise = smooth((age + 16 - Math.abs(39 - x) / 6.5) / 10);
    const top = Math.round(25 * (1 - rise));
    ctx.rect(x * cellW, top * cellH, cellW * 2, cellH * (25 - top));
    if (top > 0 && top < 25) edge.write(x, top - 1, "▄▄", 13);
  }
  ctx.clip();
  t.block(0, 0, 360, 270, c.black);
  draw();
  ctx.restore();
  edge.draw(t);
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
