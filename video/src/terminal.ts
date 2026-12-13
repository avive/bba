// Illustration layer for the close-ups and Sunday ride. Text mode lives in vga.ts.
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
  cursor(x: number, y: number, age: number, size = 10) {
    if (age < 0 || Math.floor(age / 16) % 2 === 0) this.block(x, y, size, size, ink.mint);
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
