// Tints for the jump and the cursor close-up. PC cells use the VGA palette.
export const ink = { black: "#020411", mint: "#55ff9b", white: "#f4fcff" };

export class Terminal {
  constructor(
    readonly ctx: CanvasRenderingContext2D,
    readonly frame: number,
    readonly presentationFrame?: number,
  ) {}
  block(x: number, y: number, w: number, h: number, color: string) {
    this.ctx.fillStyle = color;
    this.ctx.fillRect(x, y, w, h);
  }
  // The closing zoom and typing use a solid cursor. A waiting cursor
  // keeps the same 16-frame period when a shot changes speed.
  cursorOn(age: number) {
    const clock = this.presentationFrame === undefined ? age : this.presentationFrame;
    return age < 0 || Math.floor(clock / 16) % 2 === 0;
  }
  cursor(x: number, y: number, age: number, size = 10) {
    if (this.cursorOn(age)) this.block(x, y, size, size, ink.mint);
  }
}
