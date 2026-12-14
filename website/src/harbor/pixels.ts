// Hardware-sized pixels for the harbor. The water is a separate, fine-resolution surface.
export const ink = "#060c22",
  navy = "#10254a",
  ice = "#92ffed",
  teal = "#27d6c5",
  gold = "#ffad4b",
  light = "#fff2ca",
  red = "#ff613c";
export const round = Math.round;
export function dice(seed: number) {
  return () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
}

export function bitmap(w: number, h: number) {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  return new Pixels(c.getContext("2d")!);
}

export class Pixels {
  readonly c: CanvasRenderingContext2D;
  constructor(ctx: CanvasRenderingContext2D) {
    this.c = ctx;
    ctx.imageSmoothingEnabled = false;
  }
  box(x: number, y: number, w: number, h: number, color: string) {
    this.c.fillStyle = color;
    this.c.fillRect(round(x), round(y), round(w), round(h));
  }
  line(x: number, y: number, X: number, Y: number, col: string, n = 1) {
    const steps = Math.max(1, Math.ceil(Math.max(Math.abs(X - x), Math.abs(Y - y))));
    this.c.fillStyle = col;
    for (let i = 0; i <= steps; i++)
      this.c.fillRect(round(x + ((X - x) * i) / steps), round(y + ((Y - y) * i) / steps), n, n);
  }
  stamp(x: number, y: number, art: string[], palette: Record<string, string>, mag = 1) {
    art.forEach((row, j) => {
      for (let i = 0; i < row.length; i++) {
        const col = palette[row[i]!];
        if (col) this.box(x + i * mag, y + j * mag, mag, mag, col);
      }
    });
  }
  glow(x: number, y: number, r: number, color: string, alpha = 1) {
    const c = this.c,
      g = c.createRadialGradient(x, y, 0, x, y, r);
    g.addColorStop(0, color);
    g.addColorStop(0.28, color + "65");
    g.addColorStop(1, color + "00");
    c.save();
    c.globalAlpha *= alpha;
    c.globalCompositeOperation = "lighter";
    c.fillStyle = g;
    c.fillRect(x - r, y - r, 2 * r, 2 * r);
    c.restore();
  }
  wire(x: number, y: number, X: number, Y: number, sag: number, shade: string) {
    const d = Math.abs(X - x);
    for (let i = 0; i <= d; i++) {
      const a = i / d;
      this.box(x + (X - x) * a, y + (Y - y) * a + sag * 4 * a * (1 - a), 1, 1, shade);
    }
  }
}

const bitmaps: Record<string, string> = {
  A: "0e1111111f1111",
  B: "1e11111e11111e",
  C: "0e11101010110e",
  D: "1e11111111111e",
  E: "1f10101e10101f",
  F: "1f10101e101010",
  G: "0e11101311110f",
  H: "1111111f111111",
  I: "0e04040404040e",
  J: "0101010101110e",
  K: "11121418141211",
  L: "1010101010101f",
  M: "111b1515111111",
  N: "11191915131311",
  O: "0e11111111110e",
  P: "1e11111e101010",
  Q: "0e11111115120d",
  R: "1e11111e141211",
  S: "0f10100e01011e",
  T: "1f040404040404",
  U: "1111111111110e",
  V: "11111111110a04",
  W: "1111111515150a",
  X: "11110a040a1111",
  Y: "11110a04040404",
  Z: "1f01020408101f",
  "0": "0e11131519110e",
  "1": "040c040404040e",
  "2": "0e11010204081f",
  "3": "1f02040601110e",
  "4": "02060a121f0202",
  "5": "1f101e0101110e",
  "6": "0708101e11110e",
  "7": "1f010204080808",
  "8": "0e11110e11110e",
  "9": "0e11110f01021c",
  " ": "00000000000000",
  "!": "04040404040004",
  '"': "0a0a0a00000000",
  "#": "0a0a1f0a1f0a0a",
  $: "040f140e051e04",
  "%": "19190204081313",
  "&": "0c12140815120d",
  "'": "04040800000000",
  "(": "02040808080402",
  ")": "08040202020408",
  "*": "0004150e150400",
  "+": "0004041f040400",
  ",": "00000000040408",
  "-": "0000001f000000",
  ".": "00000000000c0c",
  "/": "00010204081000",
  ":": "000c0c000c0c00",
  ";": "000c0c000c0408",
  "<": "02040810080402",
  "=": "00001f001f0000",
  ">": "08040201020408",
  "?": "0e110102040004",
  "@": "0e11151716100e",
  "[": "0e08080808080e",
  "\\": "00100804020100",
  "]": "0e02020202020e",
  "^": "040a1100000000",
  _: "0000000000001f",
  "|": "04040404040404",
  a: "00000e010f110f",
  b: "1010161911111e",
  c: "00000e1110110e",
  d: "01010d1311110f",
  e: "00000e111f100e",
  f: "0304081e080808",
  g: "00000f110f010e",
  h: "10101619111111",
  i: "04000c0404040e",
  j: "0200060202120c",
  k: "10101214181412",
  l: "0c04040404040e",
  m: "00001a15151515",
  n: "00001619111111",
  o: "00000e1111110e",
  p: "00001e111e1010",
  q: "00000f110f0101",
  r: "00001619101010",
  s: "00000f100e011e",
  t: "08081e08080906",
  u: "0000111111130d",
  v: "00001111110a04",
  w: "0000111115150a",
  x: "0000110a040a11",
  y: "000011110f010e",
  z: "00001f0204081f",
};
export function dots(ch: string, x: number, y: number) {
  const rows = bitmaps[ch];
  if (!rows) throw Error("Unknown character " + ch);
  return parseInt(rows.slice(y * 2, y * 2 + 2), 16) & (16 >> x);
}
