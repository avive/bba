import { pc } from "./pc";
import { clamp } from "./timeline";

// A 360 by 270 grid rendered at 4x, with a 16-colour phosphor palette.
export const ink = {
  black: "#020411",
  blue: "#191869",
  green: "#009d77",
  teal: "#108eae",
  red: "#ff5041",
  violet: "#7824aa",
  gold: "#ff982c",
  gray: "#a3b6da",
  slate: "#475891",
  azure: "#4265ff",
  mint: "#55ff9b",
  cyan: "#42f4ff",
  coral: "#ff6979",
  pink: "#ff45c7",
  yellow: "#ffe462",
  white: "#f4fcff",
};
export type Surface = CanvasRenderingContext2D;

export class Terminal {
  constructor(
    readonly ctx: Surface,
    readonly frame: number,
  ) {}
  block(x: number, y: number, w: number, h: number, color: string) {
    this.ctx.fillStyle = color;
    this.ctx.fillRect(x, y, w, h);
  }
  text(x: number, y: number, value: string, color: string, size = 10, high = size * 1.25) {
    const dx = size / 8,
      dy = high / 8;
    this.ctx.fillStyle = color;
    for (let i = 0; i < value.length; i++) {
      const glyph = pc[value.charCodeAt(i) - 32];
      if (!glyph) throw Error("Missing bitmap for " + value[i]);
      for (let row = 0; row < 8; row++) {
        for (let col = 0; col < 8; col++) {
          if ((glyph[row] & (1 << col)) !== 0) {
            const left = Math.round((x + size * i + col * dx) * 4) / 4;
            const top = Math.round((y + row * dy) * 4) / 4;
            this.ctx.fillRect(left, top, Math.ceil(dx * 4) / 4, Math.ceil(dy * 4) / 4);
          }
        }
      }
    }
    return x + size * value.length;
  }
  center(y: number, value: string, color: string, size = 10, high = size * 1.25) {
    return this.text(180 - (value.length * size) / 2, y, value, color, size, high);
  }
  // Emit the CP437 shades ░▒▓█ as one continuous raster, including the cell edges.
  shade(x: number, y: number, w: number, h: number, color: string, depth: number) {
    if (depth === 4) return this.block(x, y, w, h, color);
    this.ctx.fillStyle = color;
    for (let j = 0; j < h; j++)
      for (let i = 0; i < w; i++)
        if (((i + j) % 2) * 2 + (j % 2) < depth) this.ctx.fillRect(x + i, y + j, 1, 1);
  }
  wings(y: number, length: number, color: string, gap = 4) {
    for (let i = 0; i < 4; i++) {
      const distance = length / 2 + gap + i * 7;
      this.shade(180 - distance - 6, y, 6, 9, color, 4 - i);
      this.shade(180 + distance, y, 6, 9, color, 4 - i);
    }
  }
  cursor(x: number, y: number, age: number, size = 10) {
    if (age < 0 || Math.floor(age / 16) % 2 === 0) this.block(x, y, size, size, ink.mint);
  }
  type(x: number, y: number, value: string, age: number, duration: number, size = 10, color = ink.white) {
    const n = Math.floor(clamp(age / duration) * value.length);
    this.cursor(this.text(x, y, value.slice(0, n), color, size), y, age - duration, size);
  }
  line(x1: number, y1: number, x2: number, y2: number, color: string, weight = 1) {
    const steps = Math.max(1, Math.abs(x2 - x1), Math.abs(y2 - y1));
    this.ctx.fillStyle = color;
    for (let step = 0; step <= steps; step++) {
      this.ctx.fillRect(
        Math.round(x1 + ((x2 - x1) * step) / steps),
        Math.round(y1 + ((y2 - y1) * step) / steps),
        weight,
        weight,
      );
    }
  }
  window(x: number, y: number, w: number, h: number, color: string) {
    for (const n of [0, 2]) {
      this.block(x + n, y + n, w - 2 * n, 0.75, color);
      this.block(x + n, y + h - n, w - 2 * n, 0.75, color);
      this.block(x + n, y + n, 0.75, h - 2 * n, color);
      this.block(x + w - n, y + n, 0.75, h - 2 * n + 0.75, color);
    }
  }
}
