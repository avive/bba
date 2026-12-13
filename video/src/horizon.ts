import { Terminal, ink as c } from "./terminal";
import { smooth, clamp } from "./timeline";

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
