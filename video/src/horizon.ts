import { Terminal, ink as c } from "./terminal";
import { smooth, clamp } from "./timeline";

// Nine rows of solid and shaded blocks. Reflect a stripe of the sky in the
// upper half, then the pink sunset below the horizon.
const alphabet: Record<string, number[]> = {
  H: [99, 99, 99, 99, 127, 99, 99, 99, 99],
  Y: [99, 99, 99, 54, 28, 28, 28, 28, 28],
  P: [126, 99, 99, 99, 126, 96, 96, 96, 96],
  E: [127, 96, 96, 96, 126, 96, 96, 96, 127],
  R: [126, 99, 99, 99, 126, 108, 102, 99, 99],
  G: [62, 99, 96, 96, 111, 99, 99, 99, 62],
  O: [62, 99, 99, 99, 99, 99, 99, 99, 62],
  U: [99, 99, 99, 99, 99, 99, 99, 99, 62],
  N: [99, 115, 115, 123, 123, 111, 111, 103, 99],
  D: [124, 102, 99, 99, 99, 99, 99, 102, 124],
};

function star(t: Terminal, x: number, y: number, r: number, color: string) {
  t.block(x - r, y, 2 * r + 1, 1, color);
  t.block(x, y - r, 1, 2 * r + 1, color);
  if (r > 2) t.block(x - 1, y - 1, 3, 3, c.white);
}

export function wordmark(t: Terminal, top: number, scale: number, age: number) {
  const text = "HYPERGROUND",
    w = scale * 87,
    h = scale * 11.25;
  const { ctx } = t;
  ctx.save();
  ctx.translate(180 - w / 2, top);
  ctx.scale(scale, scale * 1.25);
  const colors = [c.white, c.cyan, c.cyan, c.azure, c.white, c.violet, c.pink, c.coral, c.yellow];
  const cells = (draw: (x: number, y: number) => void) => {
    for (let i = 0; i < text.length; i++) {
      alphabet[text[i]].forEach((mask, row) => {
        for (let col = 0; col < 7; col++) {
          if (mask & (64 >> col)) draw(i * 8 + col + (4 - row) * 0.18, row);
        }
      });
    }
  };
  cells((x, y) => t.block(x - 0.42, y - 0.33, 2, 2.36, c.black));
  cells((x, y) => t.block(x + 0.36, y + 0.74, 1.08, 1.12, c.blue));
  cells((x, y) => t.block(x + 0.15, y + 0.42, 1.08, 1.12, c.violet));
  cells((x, y) => {
    t.block(x, y, 1.05, 1.04, colors[y]);
    if (y === 0 || y === 4 || y === 8) t.block(x, y, 1.04, 0.22, c.white);
    if (y === 2 || y === 6) t.block(x, y + 0.6, 1.04, 0.4, y === 2 ? c.teal : c.violet);
    if (Math.abs(x - (age - 30) * 2.6) < 1.4) t.block(x, y, 1.05, 1.04, c.white);
  });
  ctx.restore();
  for (const [x, y, offset] of [
    [0.1, 0, 0],
    [0.77, 1, 25],
    [0.97, 0, 49],
  ]) {
    const r = Math.round(5 * Math.max(0, Math.sin((age - offset) * 0.115)));
    if (r) star(t, Math.round(180 + w * (x - 0.5)), Math.round(top + y * h), r, c.white);
  }
}

export const ridge = (x: number) =>
  Math.round(
    (0.52 +
      0.24 * Math.cos(x * 0.103) +
      0.13 * Math.sin(x * 0.21) +
      0.065 * Math.cos(x * 0.39) +
      0.03 * Math.sin(x * 1.7)) *
      (15 + Math.abs(x - 180) * 0.31),
  );

export function horizon(t: Terminal, base: number, radius: number, age: number, floor: number) {
  const { ctx } = t;
  ctx.save();
  ctx.beginPath();
  ctx.rect(0, 0, 360, base + floor);
  ctx.clip();
  const rise = smooth(age / 27);
  const sun = Math.round(base + radius * (1 - 1.36 * rise));
  const light = ctx.createRadialGradient(180, sun, 0, 180, sun, radius * 2.5);
  light.addColorStop(0, c.pink);
  light.addColorStop(0.46, "#571270");
  light.addColorStop(0.78, "#160e42");
  light.addColorStop(1, c.black);
  ctx.fillStyle = light;
  ctx.fillRect(0, 0, 360, base);
  for (let i = 0; i < 102; i++) {
    const x = (i * 139 + 15) % 360,
      y = (i * i * 7 + 17 * i + 3) % Math.max(1, base - 4);
    const sparkle = (age + i * 21) % 85;
    star(t, x, y, i % 9 === 0 && sparkle < 16 ? 2 : 0, [c.slate, c.cyan, c.gray, c.pink][i % 4]);
  }
  // A disk with wider gaps near the horizon. The evening light falls in steps.
  for (let y = -radius; y <= radius; y++) {
    const half = Math.round(Math.sqrt(radius * radius - y * y));
    const z = (y + radius) / (2 * radius);
    if (z > 0.27 && (y + radius) % 6 < Math.floor(z * 5)) continue;
    t.block(
      180 - half,
      sun + y,
      half * 2,
      1,
      z < 0.22 ? c.yellow : z < 0.36 ? c.gold : z < 0.5 ? c.coral : c.pink,
    );
  }
  for (let x = 0; x < 360; x++) {
    const peak = Math.round((ridge(x) * radius) / 53);
    const back = Math.round((ridge(360 - x) * radius) / 61 + 4);
    t.block(x, base - back, 1, back, c.violet);
    t.block(x, base - back, 1, 1, c.pink);
    t.block(x, base - peak, 1, peak, c.blue);
    t.block(x, base - peak, 1, 1, c.azure);
    for (let y = 2; y < peak; y += 2)
      if (ridge(x - 1) < ridge(x + 1) && (x + y / 2) % 3 === 0) t.block(x, base - peak + y, 1, 1, c.azure);
    const near = Math.round((ridge(x + 15) * radius) / 100);
    t.block(x, base - near, 1, near, c.black);
    t.block(x, base - near, 1, 1, c.teal);
  }
  t.block(0, base, 360, floor, c.black);
  for (let i = -10; i <= 10; i++) t.line(180 + i * 6, base, 180 + i * 54, base + floor, c.blue);
  for (let i = 0; i < 8; i++) {
    const offset = clamp((i + (age % 36) / 36) / 8);
    t.block(0, base + Math.floor(floor * offset ** 2), 360, 1, i < 3 ? c.violet : c.blue);
  }
  t.block(0, base, 360, 1, c.pink);
  ctx.restore();
}
