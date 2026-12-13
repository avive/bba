import { Screen } from "./vga";
// Mia's Sunday morning. All measurements are in the terminal's pixel grid.
// Far bank, river, bridge, riders and the foreground pass at different speeds.
import { Terminal, ink as c } from "./terminal";
import { smooth, start } from "./timeline";

const tau = Math.PI * 2;
function oval(t: Terminal, x: number, y: number, w: number, h: number, color: string) {
  for (let row = -h; row <= h; row++) {
    const half = Math.round(w * Math.sqrt(Math.max(0, 1 - (row * row) / (h * h))));
    t.block(Math.round(x) - half, Math.round(y) + row, 2 * half + 1, 1, color);
  }
}

function dome(t: Terminal, x: number, y: number, r: number) {
  t.block(x - 1, y - r - 14, 2, 16, c.blue);
  t.block(x - 3, y - r - 8, 6, 8, c.violet);
  t.block(x - 2, y - r - 6, 4, 5, c.blue);
  oval(t, x, y, r, r, c.violet);
  oval(t, x - 2, y + 2, r - 1, r, c.blue);
  for (let j = -3; j <= 3; j++) {
    const d = (j * r) / 4;
    for (let i = 0; i < r; i++) {
      const v = Math.sqrt(1 - (i / r) ** 2);
      t.block(Math.round(x + d * v), y - i, 1, 1, c.violet);
    }
  }
  t.block(x - r - 2, y, 2 * r + 4, 2, c.coral);
  t.block(x - r, y + 2, 2 * r, 21, c.blue);
  for (let i = -r + 2; i < r; i += 5) t.block(x + i, y + 3, 2, 10, c.violet);
}

function colosseum(t: Terminal, x: number) {
  // Elliptical tiers. Narrow the arches towards both ends of the facade.
  for (let column = 0; column < 133; column++) {
    const v = (column - 66) / 66;
    const y = 63 + Math.floor(10 * (1 - v * v)) + Math.min(23, Math.max(0, column - 54));
    t.block(x + column, y, 1, 140 - y, c.blue);
    t.block(x + column, y, 1, 1, c.gold);
    t.block(x + column, y + 2, 1, 2, c.violet);
    for (const row of [86, 103, 120]) {
      const top = row - Math.floor(v * v * 8);
      if (top > y) t.block(x + column, top, 1, 2, c.violet);
    }
  }
  for (let j = -8; j <= 8; j++) {
    const v = Math.sin(j * 0.18);
    const left = x + 66 + Math.round(v * 65);
    const half = Math.max(1, Math.round(Math.cos(j * 0.18) * 3.5));
    for (const row of [86, 103, 120]) {
      if (row === 86 && j >= 0) continue;
      const y = row - Math.floor(v * v * 8) + 8;
      oval(t, left, y, half, 4, c.black);
      t.block(left - half, y, half * 2 + 1, 7, c.black);
      t.block(left + half + 1, y, 1, 7, c.violet);
    }
    if (j < 0) t.block(left - 1, 74 - Math.floor(v * v * 8), 2, 4, c.black);
  }
}

function pine(t: Terminal, x: number, y: number, h: number) {
  t.block(x - 1, y - h, 3, h, c.black);
  for (let j = -2; j <= 2; j++) {
    t.line(x, y - h * 0.57, x + j * h * 0.21, y - h + Math.abs(j) * 3, c.black, 2);
    oval(t, x + j * h * 0.22, y - h + Math.abs(j) * 2, Math.round(h * 0.19), Math.round(h * 0.12), c.black);
  }
}

function panorama(t: Terminal, age: number) {
  const { ctx } = t;
  const sky = ctx.createLinearGradient(0, 0, 0, 140);
  sky.addColorStop(0, c.black);
  sky.addColorStop(0.22, c.blue);
  sky.addColorStop(0.49, c.violet);
  sky.addColorStop(0.72, c.pink);
  sky.addColorStop(0.93, c.coral);
  sky.addColorStop(1, c.gold);
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 360, 141);
  const sun = 173 + Math.floor(age * 0.04);
  const light = ctx.createRadialGradient(sun, 86, 10, sun, 86, 90);
  light.addColorStop(0, c.yellow);
  light.addColorStop(0.5, "#ff702691");
  light.addColorStop(1, "#ff812500");
  ctx.fillStyle = light;
  ctx.fillRect(0, 0, 360, 140);
  for (let j = -42; j <= 42; j++) {
    const w = Math.round(Math.sqrt(42 * 42 - j * j));
    if (j > 0 && j % 6 < j / 12) continue;
    t.block(sun - w, 89 + j, w * 2, 1, j < -12 ? c.white : j < 10 ? c.yellow : c.gold);
  }
  for (let i = 0; i < 35; i++) {
    const x = ((i * 103 + 43 - Math.floor(age * 0.09)) % 420) - 12;
    t.block(x, 42 + ((i * 17) % 65), 3 + ((i * 11) % 28), 1, i % 2 ? c.coral : c.pink);
  }
  for (let i = 0; i < 7; i++) {
    const x = 80 + i * 14 + Math.floor(age * 0.45);
    const y = Math.round(51 + 6 * Math.sin(i * 1.2) - i * 2 + Math.sin(age * 0.04 + i) * 3);
    const wing = Math.round(2 * Math.sin(0.48 * age + i * 0.8));
    t.line(x - 3, y + wing, x, y, c.black);
    t.line(x + 3, y + wing, x, y, c.black);
  }
  for (let i = 0; i < 51; i++) {
    const x = i * 9 - Math.floor(age * 0.2);
    const y = 103 + Math.floor(8 * Math.sin(i * 0.37) + 6 * Math.sin(i * 3.7));
    t.block(x, y, 10, 140 - y, c.violet);
    t.block(x + 1, y - 3, 2, 4, c.violet);
    for (let j = 0; j < 3; j++) t.block(x + j * 3 + 1, y + 3, 1, 3, i % 3 ? c.coral : c.blue);
  }
  dome(t, 76 - Math.floor(age * 0.32), 100, 24);
  dome(t, 115 - Math.floor(age * 0.32), 107, 12);
  colosseum(t, 258 - Math.floor(age * 0.44));
  for (let i = 0; i < 30; i++) {
    const x = i * 19 - Math.round(age * 0.54);
    const y = 117 + Math.round(5 * Math.sin(5 * i));
    t.block(x, y, 21, 141 - y, c.blue);
    t.block(x - 1, y, 22, 2, c.black);
    for (let k = 0; k < 4; k++) t.block(x + 4 * k + 2, y + 5, 2, 4, i % 4 === 1 ? c.gold : c.black);
  }
  for (const x of [15, 39, 142, 284, 438]) pine(t, x - Math.round(age * 0.68), 140, x % 2 === 0 ? 33 : 48);
  t.block(0, 137, 360, 4, c.black);

  // Mirror the actual riverbank into ripples. Sample only the completed sky
  // so scrubbing backwards or rendering frames in parallel is deterministic.
  t.block(0, 141, 360, 55, c.blue);
  ctx.save();
  ctx.globalAlpha = 0.71;
  for (let i = 0; i < 54; i++) {
    const shift = Math.round(4 * Math.sin(0.19 * age + i * 0.51) + 3 * Math.cos(0.11 * age + i * 12));
    ctx.drawImage(ctx.canvas, 0, (135 - i * 2) * 4, 1440, 4, shift, 141 + i, 360, 1);
  }
  ctx.restore();
  for (let i = 0; i < 125; i++) {
    const x = (115 + i * 89 - Math.floor(age * (0.1 + (i % 5) * 0.05))) % 390;
    const y = 142 + ((i * 17) % 53);
    const onSun = Math.abs(x - sun) < 26 + 12 * Math.sin(i);
    t.block(x, y, 2 + ((i * 19) % 13), 1, onSun ? c.gold : i % 3 ? c.azure : c.violet);
  }
  // Stone bridge and the bright edge of the path.
  for (let x = 0; x < 360; x++) {
    const d = ((x + Math.round(age * 0.9)) % 111) - 55;
    const h = Math.round(52 - 44 * Math.sqrt(Math.max(0, 1 - (d / 51) ** 2)));
    t.block(x, 123, 1, h, c.black);
    t.block(x, 123 + h, 1, 1, c.violet);
  }
  t.block(0, 123, 360, 1, c.coral);
  t.block(0, 194, 360, 76, c.black);
  t.block(0, 194, 360, 2, c.violet);
  t.block(0, 201, 360, 1, c.pink);
  t.block(0, 207, 360, 35, c.blue);
  t.block(0, 227, 360, 1, c.violet);
  for (let i = 0; i < 13; i++) {
    const x = i * 39 - (Math.round(age * 3.6) % 39);
    t.block(x, 231, 22, 2, c.coral);
    t.block(x + 8, 211, 12, 1, c.violet);
  }
}

type Point = [number, number];
// Solve the two equal links on the forward side of the hip-to-pedal line.
function knee([hx, hy]: Point, [fx, fy]: Point): Point {
  const x = fx - hx,
    y = fy - hy,
    d = Math.hypot(x, y);
  const k = Math.sqrt(Math.max(0, 22 * 22 - (d * d) / 4)) / d;
  return [(hx + fx) / 2 + y * k, (hy + fy) / 2 - x * k];
}

function cyclist(t: Terminal, distance: number, coat: string, jersey: string) {
  const crank = distance / 41,
    angle = distance / 22;
  const hip: Point = [41, 1 + Math.sin(2 * crank) * 1.2];
  const limb = (a: Point, b: Point, w: number, color: string) => {
    t.line(a[0] - w / 2, a[1] - w / 2, b[0] - w / 2, b[1] - w / 2, color, w);
  };
  function leg(a: number, far: boolean) {
    const pedal: Point = [54 + 10 * Math.cos(a), 38 + 10 * Math.sin(a)];
    const ankle: Point = [pedal[0] - 4, pedal[1] - 4];
    const joint = knee(hip, ankle);
    limb(hip, joint, 8, far ? c.blue : c.slate);
    limb(joint, ankle, 5, far ? c.violet : c.gold);
    limb(ankle, [pedal[0] + 3, pedal[1] - 1], 4, far ? c.slate : c.white);
    limb([54, 38], pedal, 2, c.gray);
  }
  leg(crank + Math.PI, true);
  for (const x of [23, 90]) {
    for (let j = 0; j < 8; j++) {
      const a = angle + (j * tau) / 8;
      limb([x, 38], [x + 20 * Math.cos(a), 38 + 20 * Math.sin(a)], 1, c.slate);
    }
    for (let j = 0; j < 145; j++) {
      const a = (j * tau) / 145;
      const point: Point = [x + 22 * Math.cos(a), 38 + 22 * Math.sin(a)];
      limb(point, point, 3, c.black);
    }
    for (let j = 0; j < 145; j++) {
      const a = (j * tau) / 145;
      const point: Point = [x + 22 * Math.cos(a), 38 + 22 * Math.sin(a)];
      limb(point, point, 1, j < 75 ? c.cyan : c.white);
    }
  }
  for (const [a, b] of [
    [
      [23, 38],
      [43, 11],
    ],
    [
      [23, 38],
      [54, 38],
    ],
    [
      [43, 11],
      [54, 38],
    ],
    [
      [43, 11],
      [79, 11],
    ],
    [
      [79, 11],
      [54, 38],
    ],
    [
      [79, 11],
      [90, 38],
    ],
  ] as [Point, Point][])
    limb(a, b, 3, jersey);
  limb([40, 4], [43, 11], 2, c.gray);
  limb([34, 4], [47, 4], 3, c.black);
  limb([76, 3], [79, 11], 2, c.gray);
  limb([76, 3], [86, 3], 3, c.cyan);
  limb([86, 3], [86, 8], 2, c.cyan);
  oval(t, 54, 38, 4, 4, c.yellow);
  leg(crank, false);
  const shoulder: Point = [61, -18 + Math.sin(2 * crank) * 0.7];
  limb(hip, shoulder, 13, coat);
  limb([43, hip[1] - 6], [58, shoulder[1] - 5], 3, jersey);
  limb(shoulder, [69, -3], 6, coat);
  limb([69, -3], [82, 2], 4, c.gold);
  limb([61, -19], [67, -26], 6, c.gold);
  oval(t, 69, -28, 8, 9, c.gold);
  t.block(74, -29, 5, 3, c.black);
  t.block(78, -26, 2, 2, c.gold);
  oval(t, 68, -33, 10, 6, coat);
  t.block(60, -33, 21, 3, c.white);
  t.block(62, -37, 11, 2, jersey);
}

export function sunday(t: Terminal, age: number) {
  const { ctx } = t;
  ctx.save();
  panorama(t, age);
  for (const [offset, y, scale, coat, jersey] of [
    [206, 166, 0.79, c.pink, c.yellow],
    [110, 172, 0.96, c.cyan, c.coral],
  ] as const) {
    const x =
      offset + Math.round(9 * Math.sin(age * 0.033 + offset) + age * 0.2 - 80 * (1 - smooth(age / 39)));
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(scale, scale);
    oval(t, 55, 62, 60, 3, c.black);
    cyclist(t, (age * 3.6) / scale + x, coat, jersey);
    ctx.restore();
  }
  for (let i = 0; i < 8; i++) {
    const x = i * 79 - (Math.floor(age * 6) % 79);
    t.line(x, 248, x - 18, 266, c.violet, 3);
    t.block(x - 4, 245, 74, 1, c.teal);
  }
  const clock = new Screen();
  clock.write(23, 7, "SUNDAY   08:00", 14);
  clock.write(52, 7, "ROME", 15);
  clock.draw(t, 2);
  if (age < start.jump - start.sunday - 16) clock.cursor(t, 38, 7, age, 2);
  ctx.restore();
}
