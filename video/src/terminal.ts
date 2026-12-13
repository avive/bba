// Tints for the jump and the cursor close-up. PC cells use the VGA palette.
export const ink = { black: "#020411", mint: "#55ff9b", white: "#f4fcff" };

export class Terminal {
  constructor(
    readonly ctx: CanvasRenderingContext2D,
    readonly frame: number,
  ) {}
  block(x: number, y: number, w: number, h: number, color: string) {
    this.ctx.fillStyle = color;
    this.ctx.fillRect(x, y, w, h);
  }
  cursor(x: number, y: number, age: number, size = 10) {
    if (age < 0 || Math.floor(age / 16) % 2 === 0) this.block(x, y, size, size, ink.mint);
  }
}
