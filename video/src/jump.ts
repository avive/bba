import { avatar } from "./transitions";
// Freeze one frame of the ride as an ANSI picture. Each streak starts at
// a cell of that picture and takes its colour from the pixels underneath.
import { sunday } from "./rome";
import { Terminal } from "./terminal";
import { cellH, cellW, colors, glyph, Screen } from "./vga";
import { clamp, smooth, start, width, height } from "./timeline";

type Cell = { x: number; y: number; ink: number; strength: number; mark: number; order: number };
function capture() {
  const image = document.createElement("canvas");
  image.width = width;
  image.height = height;
  const ctx = image.getContext("2d")!;
  ctx.scale(4, 4);
  sunday(new Terminal(ctx, start.freeze - 16), start.freeze - start.sunday - 16);
  const small = document.createElement("canvas");
  small.width = 80;
  small.height = 25;
  const sample = small.getContext("2d")!;
  sample.imageSmoothingQuality = "high";
  sample.drawImage(image, 0, 0, 80, 25);
  const bytes = sample.getImageData(0, 0, 80, 25).data;
  const cells: Cell[] = [];
  const mosaic = new Screen();
  for (let y = 0; y < 25; y++)
    for (let x = 0; x < 80; x++) {
      const i = x + y * 80,
        offset = i * 4;
      const r = bytes[offset],
        g = bytes[offset + 1],
        b = bytes[offset + 2];
      const light = (r + g + b) / 765;
      const ink =
        g > 180 && b > 166
          ? 15
          : g > 175
            ? 14
            : g > r && g > b * 0.33
              ? 11
              : r > b * 1.24
                ? 12
                : r > b * 0.62
                  ? 13
                  : 9;
      const density = Math.min(5, Math.floor(Math.sqrt(light) * 6));
      const ch = [".", "·", "░", "▒", "▓", "█"][density];
      if (light > 0.05) mosaic.write(x, y, ch, ink);
      if (light < 0.08) continue;
      const order = (x * 73 + y * 43 + x * y * 3) % 127;
      const mark = light > 0.72 ? 219 : order % 9 === 0 ? 42 : order % 3 === 0 ? 250 : 46;
      cells.push({ x: (x - 39.5) * cellW, y: (y - 12) * cellH, ink, strength: light, mark, order });
    }
  return { cells, mosaic };
}
let picture: ReturnType<typeof capture> | undefined;

// The derivative of distance ramps up from zero and stays continuous
// where the camera reaches cruising speed. A finite shutter opens wider
// as it accelerates. No particle simulation depends on a previous frame.
function travel(age: number) {
  const u = Math.max(0, age - 32);
  return u < 26 ? (u * u * u) / 13520 : 1.3 + (u - 26) * 0.15;
}
export function drive(age: number) {
  return smooth((age - 34) / 23) * (1 - smooth((age - 95) / 13));
}

export function jump(t: Terminal, age: number) {
  const { cells, mosaic } = (picture ??= capture());
  const { ctx } = t;
  const power = drive(age);
  const resolve = smooth((age - 15) / 15);
  const exit = smooth((age - 95) / 14);
  ctx.save();
  if (resolve < 1) {
    ctx.globalAlpha = 1 - resolve;
    mosaic.draw(t);
  }
  if (resolve > 0 && exit < 1) {
    const dist = travel(age);
    const exposure = dist - travel(age - 4.4);
    ctx.translate(180, 135);
    const squeeze = 1 - 0.18 * Math.sin(Math.PI * clamp((age - 21) / 21));
    ctx.scale(squeeze, squeeze);
    ctx.rotate(power * (age - 48) * 0.0025);
    ctx.globalCompositeOperation = "lighter";
    ctx.imageSmoothingEnabled = false;
    const travellers: { x: number; y: number; size: number; ink: number; alpha: number }[] = [];
    // Project several planes of the very same cells. The offsets keep
    // strokes from the bright solar disk from all crossing the eye at once.
    for (const { x, y, ink, strength, mark, order } of cells) {
      const radius = Math.hypot(x, y);
      if (radius < 8) continue;
      const depth = 132 / radius;
      const stagger = order / 127;
      const first = depth - dist;
      const period = 3.3 + stagger * 2;
      for (let plane = 0; plane <= 3; plane++) {
        const z = first + plane * period;
        if (z > 9 || z + exposure < 0.53) continue;
        const head = 132 / Math.max(0.52, z);
        const tail = 132 / (z + exposure);
        const length = Math.max(0, head - tail);
        const far = plane === 0 ? 1 : power * 0.74;
        const opacity =
          resolve *
          (1 - exit) *
          far *
          clamp((9 - z) / 3) *
          clamp((z + exposure - 0.53) * 5) *
          (1 - power * (1 - clamp(2.8 / Math.max(1, z)) ** 2));
        if (opacity <= 0.01) continue;
        const roll = power * (0.14 * plane + 0.012 * z);
        const angle = Math.atan2(y, x) + roll;
        const dx = Math.cos(angle),
          dy = Math.sin(angle);
        if (length > 1) {
          const width = (0.27 + strength * 0.75) * (order % 11 === 0 ? 2.3 : 1);
          ctx.save();
          ctx.rotate(angle);
          const tint = colors[ink];
          const alpha = opacity * (0.25 + 0.84 * strength);
          ctx.fillStyle = tint;
          // A low-energy trail and a razor bright leading edge, drawn
          // as square-ended bands like the bars of a block character.
          ctx.globalAlpha = alpha * 0.16;
          ctx.fillRect(tail, -width * 1.7, length, width * 3.4);
          ctx.globalAlpha = alpha * 0.43;
          ctx.fillRect(tail, -width * 0.5, length, width);
          ctx.globalAlpha = alpha;
          ctx.fillRect(tail + length * 0.52, -width * 0.5, length * 0.48, width);
          ctx.fillStyle = colors[order % 6 === 0 ? 15 : ink];
          ctx.fillRect(tail + length * 0.88, -width * 0.28, length * 0.12, width * 0.56);
          ctx.restore();
        }
        if (order % 8 === 0 && z > 0.57 && head > 37 && power > 0.1) {
          travellers.push({
            x: head * dx,
            y: head * dy,
            size: head / 193,
            ink,
            alpha: clamp(opacity * 1.65) * power * smooth((head - 37) / 41),
          });
        } else if (z > 0.54) {
          const size = (mark === 219 ? 2.25 : 5.5) * (0.8 + (power * head) / 140);
          ctx.globalAlpha = opacity * (0.44 + 0.56 * strength) * (1 - 0.38 * power);
          ctx.drawImage(glyph(mark, ink), head * dx - size / 2, head * dy - size / 2, size, size);
        }
      }
    }
    // The faces from the opening PCs ride the ends of their own trails.
    // Far faces first, so a nearer machine always occludes them.
    for (const point of travellers.sort((a, b) => a.size - b.size)) {
      ctx.save();
      ctx.globalCompositeOperation = "source-over";
      ctx.globalAlpha = point.alpha;
      ctx.translate(point.x, point.y);
      ctx.scale(point.size, point.size);
      avatar(t, -8, -7, colors[point.ink], age);
      ctx.restore();
    }
    // Receding rectangular rails echo the double-line menu frame.
    for (let layer = 0; layer < 22; layer++) {
      const depth = layer * 0.56 + 0.85 - dist;
      if (depth < 0.58) continue;
      const k = 1 / depth;
      const w = k * 164,
        h = k * 121;
      ctx.save();
      ctx.rotate(0.032 * depth * power);
      ctx.globalAlpha = 0.61 * power * clamp((8 - depth) / 4);
      ctx.strokeStyle = colors[layer % 3 === 0 ? 13 : 11];
      ctx.lineWidth = 0.4 + k * 0.47;
      for (const edge of [1, 1.026]) {
        ctx.beginPath();
        for (const sign of [-1, 1])
          for (const corner of [-1, 1]) {
            ctx.moveTo(w * sign * edge * 0.62, h * corner * edge);
            ctx.lineTo(w * sign * edge, h * corner * edge);
            ctx.lineTo(w * sign * edge, h * corner * edge * 0.53);
          }
        ctx.stroke();
      }
      ctx.restore();
    }
  }
  ctx.restore();
  if (age >= 0) t.cursor(175, 130, age < 32 ? age : -1, 10);
}
