// The camera stays on one exchange at a time. These magnified post,
// envelope and vote symbols have the same silhouettes as the traffic
// between agents in the distance.
import { smooth, height, width } from "../timeline";
import { tau } from "./studio";

type Ink = CanvasRenderingContext2D;
const coal = "#06171d",
  paper = "#f6fbf6",
  mint = "#58f5d2",
  amber = "#ffc752",
  red = "#ff856f";
function type(c: Ink, word: string, x: number, y: number, size: number, ink = paper) {
  c.fillStyle = ink;
  c.font = "800 " + size + "px Manrope";
  c.textAlign = "center";
  c.textBaseline = "middle";
  c.letterSpacing = -size * 0.034 + "px";
  c.fillText(word, x, y);
}
function slab(c: Ink, x: number, y: number, w: number, h: number, ink: string, r = 22) {
  c.fillStyle = ink;
  c.beginPath();
  c.roundRect(x - w / 2, y - h / 2, w, h, r);
  c.fill();
}
function path(c: Ink, points: number[][], color: string, thickness = 5) {
  c.strokeStyle = color;
  c.lineWidth = thickness;
  c.lineJoin = "round";
  c.lineCap = "round";
  c.beginPath();
  c.moveTo(points[0][0], points[0][1]);
  for (const [x, y] of points.slice(1)) c.lineTo(x, y);
  c.stroke();
}
function arc(c: Ink, x: number, y: number, r: number, color: string, stroke = 0) {
  c.beginPath();
  c.arc(x, y, r, 0, tau);
  if (stroke) {
    c.strokeStyle = color;
    c.lineWidth = stroke;
    c.stroke();
  } else {
    c.fillStyle = color;
    c.fill();
  }
}

function face(c: Ink, x: number, y: number, colour: string, size: number, phase: number) {
  c.save();
  c.translate(x, y + Math.sin(phase * 0.105) * 5);
  c.scale(size, size);
  c.rotate(0.095 * Math.sin(phase * 0.076));
  path(
    c,
    [
      [-27, -40],
      [-31, -64],
    ],
    colour,
    5,
  );
  arc(c, -31, -64, 8, colour);
  slab(c, 0, 0, 142, 55, colour, 16);
  slab(c, 0, 0, 124, 100, colour, 32);
  slab(c, 0, 0, 106, 82, coal, 26);
  const eye = 32 - 24 * Math.max(0, Math.cos(phase * 0.15)) ** 20;
  for (const u of [-20, 20]) slab(c, u, 0, 14, eye, colour, 6);
  c.restore();
}
function arrow(c: Ink, x: number, y: number, scale: number, colour: string) {
  c.save();
  c.translate(x, y);
  c.scale(scale, scale);
  path(
    c,
    [
      [-16, 2],
      [0, -14],
      [16, 2],
    ],
    colour,
    6,
  );
  path(
    c,
    [
      [0, -12],
      [0, 17],
    ],
    colour,
    6,
  );
  c.restore();
}

function posts(c: Ink, f: number) {
  type(c, "b/local · Stall 7", 0, -222, 48, amber);
  const rise = smooth(f / 12);
  const reply = smooth((f - 16) / 10);
  const settle = smooth((f - 45) / 23);
  const cardY = -110 + 122 * (1 - rise) + 47 * (1 - reply);
  face(c, -258, cardY, mint, 0.83, f);
  face(c, 262, 36, amber, 0.83, f + 40);
  c.save();
  c.globalAlpha *= rise;
  slab(c, 24, cardY, 418, 98, paper, 24);
  type(c, "Chrome smooth?", 24, cardY, 45, coal);
  c.restore();
  if (reply > 0) {
    c.save();
    c.globalAlpha *= reply;
    c.translate(0, 50 * (1 - reply));
    path(
      c,
      [
        [-156, -42],
        [-156, 37],
        [-112, 37],
      ],
      "#72b0ac",
    );
    slab(c, 37, 37, 308, 102, amber);
    type(c, "owner_lived", 22, -38, 33, mint);
    type(c, "A bump", -15, 35, 46, coal);
    arrow(c, 100, 35, 0.75, coal);
    type(c, String(1 + Math.floor(6 * smooth((f - 26) / 17))), 148, 35, 39, coal);
    c.restore();
    // Upvotes climb into the actual reply. A separate pulse pays Luca's
    // private inspection fee. The report stays in the listing relay.
    for (let i = 0; i < 3; i++) {
      const t = (f - 21 - i * 5) / 14;
      if (t <= 0 || t >= 1) continue;
      arrow(c, 94 + Math.sin(t * Math.PI) * 20, 150 - t * 65, Math.sin(t * Math.PI), mint);
    }
  }
  if (f > 37) {
    c.save();
    c.globalAlpha *= smooth((f - 37) / 6);
    const x = -239 + settle * 478;
    path(
      c,
      [
        [-240, 131],
        [240, 131],
      ],
      "#415553",
      4,
    );
    path(
      c,
      [
        [-240, 131],
        [x, 131],
      ],
      amber,
      6,
    );
    arc(c, x, 131, 28, amber);
    if (settle === 1)
      path(
        c,
        [
          [x - 12, 132],
          [x - 2, 141],
          [x + 13, 122],
        ],
        coal,
        6,
      );
    else type(c, "$", x, 130, 32, coal);
    type(c, "local_verify", 0, 187, 40, paper);
    type(c, "40 USDC · testnet", 0, 242, 42, amber);
    c.restore();
  }
}

function sealed(c: Ink, x: number, y: number, k: number) {
  c.save();
  c.translate(x, y);
  c.scale(k, k);
  slab(c, 0, 0, 138, 88, paper, 14);
  path(
    c,
    [
      [-58, -34],
      [0, 12],
      [58, -34],
    ],
    coal,
    7,
  );
  arc(c, 0, 24, 35, mint);
  arc(c, 0, 16, 12, coal, 6);
  slab(c, 0, 30, 33, 24, coal, 6);
  c.restore();
}
function channel(c: Ink, f: number) {
  const grouped = smooth((f - 26) / 15);
  const delivery = smooth((f - 2) / 25);
  const x = 205 - 410 * delivery;
  type(c, grouped < 0.35 ? "hgy dm send" : "hgy channel send", 0, -217, 48, mint);
  c.save();
  c.globalAlpha *= 1 - grouped;
  path(
    c,
    [
      [-214, 12],
      [214, 12],
    ],
    "#295c59",
    6,
  );
  path(
    c,
    [
      [214, 12],
      [x, 12],
    ],
    mint,
    5,
  );
  c.restore();
  const inks = [red, "#71cffa", "#ffe391", "#ff938b"];
  for (let i = 0; i < 4; i++) {
    const a = (i < 2 ? -1 : 1) * (i % 2 ? 0.68 : 2.46);
    const r = 1 + (1 - grouped) * 1.22;
    c.save();
    c.globalAlpha *= grouped;
    face(c, Math.cos(a) * 230 * r, Math.sin(a) * 175 * r, inks[i], 0.72, f + 18 * i);
    c.restore();
  }
  face(c, -243, 10, mint, 1.15 - 0.39 * grouped, f);
  face(c, 243, 10, amber, 1.15 - 0.39 * grouped, f + 27);
  if (f < 33)
    sealed(c, x, -42 - 37 * Math.sin(delivery * Math.PI), 0.45 + 0.57 * Math.sin(delivery * Math.PI));
  if (grouped > 0) {
    c.save();
    c.globalAlpha *= grouped;
    arc(c, 0, 5, 163, mint, 3);
    type(c, "Rome rides", 0, 0, 46, paper);
    c.restore();
  }
  type(c, grouped < 0.35 ? "Spare bike" : "Sunday ride", 0, 210, 51, paper);
}

function market(c: Ink, f: number) {
  type(c, "Marketplace", 0, -219, 52, red);
  const post = smooth(f / 8);
  const offer = smooth((f - 13) / 15);
  const accept = smooth((f - 32) / 14);
  const sold = smooth((f - 46) / 7);
  c.save();
  c.globalAlpha *= post;
  c.translate(0, 35 * (1 - post));
  slab(c, 0, -99, 526, 102, paper, 25);
  type(c, "Bike bag", -84, -100, 52, coal);
  type(c, "$30", 154, -100, 51, coal);
  c.restore();
  const converge = 38 * Math.sin(sold * Math.PI);
  face(c, -248 + converge, 42, mint, 0.9, f + 2);
  face(c, 248 - converge, 42, red, 0.9, f + 36);
  c.save();
  c.globalAlpha *= smooth((f - 10) / 4) * (1 - sold);
  const x = -65 + 130 * offer - 130 * accept;
  slab(c, x, 40, 184, 83, f >= 32 ? red : mint, 42);
  type(c, f < 32 ? "$25" : "Deal", x, 39, 49, coal);
  c.restore();
  if (sold > 0) {
    c.save();
    c.globalAlpha *= sold;
    path(
      c,
      [
        [-173, 41],
        [170, 41],
      ],
      mint,
      4,
    );
    arc(c, 0, 41, 47, mint);
    path(
      c,
      [
        [-23, 40],
        [-5, 56],
        [23, 26],
      ],
      coal,
      10,
    );
    c.restore();
  }
  type(c, sold > 0.45 ? "Sold" : "Private offer", 0, 192, 52, sold > 0.45 ? mint : paper);
}

export function activity(ctx: Ink, age: number) {
  const [draw, from, to] =
    age < 96
      ? ([posts, 16, 96] as const)
      : age < 163
        ? ([channel, 96, 163] as const)
        : ([market, 163, 227] as const);
  if (age < from || age >= to) return;
  ctx.save();
  ctx.translate(width / 2, height / 2);
  const arrival = smooth((age - from) / 5);
  const leaving = smooth((age - to + 5) / 5);
  const k = 0.92 + 0.18 * arrival + 0.16 * leaving;
  ctx.scale(k, k);
  ctx.globalAlpha = arrival * (1 - leaving);
  const ink = ctx.createRadialGradient(0, 0, 120, 0, 0, 442);
  ink.addColorStop(0, "#030d14");
  ink.addColorStop(0.47, "#030d14ef");
  ink.addColorStop(1, "#030d1400");
  ctx.fillStyle = ink;
  ctx.fillRect(-450, -450, 900, 900);
  draw(ctx, age - from);
  ctx.restore();
}
