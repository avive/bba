// Mode 03h. A cell contains an OEM character and a PC colour attribute.
// The raster is 80 * 9 by 25 * 16, displayed on 4:3 glass.
import { pc } from "./pc.ts";
import type { Terminal } from "./terminal.ts";
import { fps, dataRate } from "./timeline.ts";

export const colors = [
  "#000000",
  "#0000aa",
  "#00aa00",
  "#00aaaa",
  "#aa0000",
  "#aa00aa",
  "#aa5500",
  "#aaaaaa",
  "#555555",
  "#5555ff",
  "#55ff55",
  "#55ffff",
  "#ff5555",
  "#ff55ff",
  "#ffff55",
  "#ffffff",
];
const glyphs: Record<string, number> = {
  "░": 176,
  "▒": 177,
  "▓": 178,
  "│": 179,
  "╣": 185,
  "║": 186,
  "╗": 187,
  "╝": 188,
  "└": 192,
  "┌": 218,
  "─": 196,
  "╚": 200,
  "╔": 201,
  "╠": 204,
  "═": 205,
  "├": 195,
  "█": 219,
  "▄": 220,
  "▌": 221,
  "▐": 222,
  "▀": 223,
  "·": 250,
};
const ansi = [0, 4, 2, 6, 1, 5, 3, 7];
export const bytesPerFrame = dataRate / (10 * fps);
const columns = 80,
  rows = 25;
export const cellW = 360 / columns,
  cellH = 270 / rows;
function bitmap(code: number, y: number) {
  if (code >= 32 && code <= 126)
    return y < 2 || y >= 14 ? 0 : pc[code - 32][Math.floor(((y - 2) * 8) / 12)];
  switch (code) {
    case 176:
      return y % 2 ? 0x44 : 0x11;
    case 177:
      return y % 2 ? 0xaa : 0x55;
    case 178:
      return y % 2 ? 0xbb : 0xee;
    case 179:
      return 8;
    case 185:
      return y === 5 || y === 9 ? 0x67 : y > 5 && y < 9 ? 0x40 : 0x44;
    case 186:
      return 0x44;
    case 187:
      return y === 5 ? 0x7f : y === 9 ? 7 : y > 5 && y < 10 ? 0x40 : y >= 10 ? 0x44 : 0;
    case 188:
      return y === 9 ? 0x7f : y === 5 ? 7 : y > 4 && y < 9 ? 0x40 : y < 5 ? 0x44 : 0;
    case 192:
      return y === 7 ? 0xf8 : y < 7 ? 8 : 0;
    case 195:
      return y === 7 ? 0xf8 : 8;
    case 196:
      return y === 7 ? 255 : 0;
    case 200:
      return y === 9 ? 0xfc : y === 5 ? 0xc0 : y > 4 && y < 9 ? 4 : y < 5 ? 0x44 : 0;
    case 201:
      return y === 5 ? 0xfc : y === 9 ? 0xc0 : y > 5 && y < 10 ? 4 : y >= 10 ? 0x44 : 0;
    case 204:
      return y === 5 || y === 9 ? 0xc4 : y > 5 && y < 9 ? 4 : 0x44;
    case 205:
      return y === 5 || y === 9 ? 255 : 0;
    case 218:
      return y === 7 ? 0xf8 : y > 7 ? 8 : 0;
    case 219:
      return 255;
    case 220:
      return y >= 8 ? 255 : 0;
    case 221:
      return 15;
    case 222:
      return 240;
    case 223:
      return y < 8 ? 255 : 0;
    case 250:
      return y === 7 || y === 8 ? 24 : 0;
    default:
      throw Error("Missing CP437 glyph " + code);
  }
}

// The BIOS duplicates the eighth bit of C0h–DFh into the ninth column.
// This lets horizontal rules and solid blocks abut without letter spacing.
const tiles = new Map<number, HTMLCanvasElement>();
export function glyph(code: number, foreground: number) {
  const key = foreground * 256 + code;
  const cached = tiles.get(key);
  if (cached) return cached;
  const tile = document.createElement("canvas");
  tile.width = 9;
  tile.height = 16;
  const ctx = tile.getContext("2d")!;
  ctx.fillStyle = colors[foreground];
  for (let y = 0; y < 16; y++) {
    const bits = bitmap(code, y);
    for (let x = 0; x < 8; x++) if (bits & (1 << x)) ctx.fillRect(x, y, 1, 1);
    if (code >= 192 && code <= 223 && bits & 128) ctx.fillRect(8, y, 1, 1);
  }
  tiles.set(key, tile);
  return tile;
}

type Cell = { code: number; fg: number; bg: number };
export class Screen {
  private cells: Cell[] = new Array(columns * rows);
  write(x: number, y: number, value: string, fg = 7, bg = 0) {
    if (
      x < 0 ||
      y < 0 ||
      x + value.length > columns ||
      y >= rows ||
      !Number.isInteger(x) ||
      !Number.isInteger(y) ||
      !Number.isInteger(fg) ||
      !Number.isInteger(bg) ||
      fg < 0 ||
      fg > 15 ||
      bg < 0 ||
      bg > 7
    )
      throw Error("Outside 80x25 at " + [x, y] + " " + value);
    for (const ch of value) {
      const code = glyphs[ch] ?? ch.charCodeAt(0);
      if (code < 32 || (code > 126 && glyphs[ch] === undefined))
        throw Error("Unsupported code page character " + ch);
      this.cells[y * columns + x++] = { code, fg, bg };
    }
    return x;
  }
  // Bright ink can only be a foreground colour on a blinking DOS display.
  halves(x: number, y: number, top: number, bottom: number) {
    if (top === bottom) this.write(x, y, "█", top);
    else if (bottom < 8) this.write(x, y, "▀", top, bottom);
    else this.write(x, y, "▄", bottom, top % 8);
  }
  center(y: number, value: string, fg: number, bg = 0) {
    return this.write(Math.floor((columns - value.length) / 2), y, value, fg, bg);
  }
  box(x: number, y: number, w: number, h: number, fg: number) {
    this.write(x, y, "╔" + "═".repeat(w - 2) + "╗", fg);
    for (let i = 1; i < h - 1; i++) {
      this.write(x, y + i, "║", fg);
      this.write(x + w - 1, y + i, "║", fg);
    }
    this.write(x, y + h - 1, "╚" + "═".repeat(w - 2) + "╝", fg);
  }
  // Serialize the same cells that get drawn. Skip runs of blanks using
  // absolute cursor positions. Each SGR, cursor command and glyph costs bytes.
  stream() {
    const bytes: number[] = [],
      ends: number[] = [];
    const esc = (op: string) => bytes.push(27, 91, ...Array.from(op, (ch) => ch.charCodeAt(0)));
    esc("0m");
    esc("2J");
    let at = -1,
      ink = -1;
    this.cells.forEach(({ code, fg, bg }, i) => {
      if (at !== i) esc(1 + Math.floor(i / 80) + ";" + (1 + (i % 80)) + "H");
      if (fg + bg * 16 !== ink) {
        esc((fg > 7 ? "1" : "0") + ";" + (30 + ansi[fg % 8]) + ";" + (40 + ansi[bg]) + "m");
        ink = fg + bg * 16;
      }
      bytes.push(code);
      ends[i] = bytes.length;
      at = i + 1;
    });
    esc("0m");
    return { bytes: new Uint8Array(bytes), ends };
  }
  draw(t: Terminal, zoom = 1, age = Infinity) {
    const { ctx } = t;
    const wire = Number.isFinite(age) ? this.stream() : null;
    const bytes = Math.floor(age * bytesPerFrame);
    let last = -1;
    ctx.save();
    // Snap cell boundaries once on the output raster. Adjacent blocks
    // share an edge even when the close-up scale is fractional.
    const edge = (v: number, middle: number) => Math.round(4 * (middle + (v - middle) * zoom)) / 4;
    ctx.imageSmoothingEnabled = false;
    this.cells.forEach(({ code, fg, bg }, i) => {
      if (wire && wire.ends[i] > bytes) return;
      last = i;
      const col = i % columns,
        row = Math.floor(i / columns);
      const x = edge(col * cellW, 180),
        y = edge(row * cellH, 135);
      const width = edge((col + 1) * cellW, 180) - x,
        height = edge((row + 1) * cellH, 135) - y;
      if (bg || zoom !== 1) t.block(x, y, width, height, colors[bg]);
      ctx.drawImage(glyph(code, fg), x, y, width, height);
    });
    ctx.restore();
    if (wire && bytes < wire.bytes.length) {
      this.cursor(t, (last + 1) % 80, Math.floor((last + 1) / 80), -1, zoom);
      return false;
    }
    return true;
  }
  cursor(t: Terminal, x: number, y: number, age: number, zoom = 1) {
    const size = cellW * zoom;
    if (age < 0 || Math.floor(age / 16) % 2 === 0)
      t.block(
        180 + (x - 40) * size,
        135 + (y - 12.5) * cellH * zoom + (cellH - cellW) * zoom * 0.65,
        size,
        size,
        colors[10],
      );
  }
}
