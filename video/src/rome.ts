import { Screen } from "./vga.ts";
import { Terminal } from "./terminal.ts";
import { smooth, start } from "./timeline.ts";

// The ride is drawn in a second notation for the same screen. Each
// character carries two vertical samples, like an ANSI editor's half-block
// brush. Only the ink can be bright. Backgrounds use the eight low colours.
class Sprite {
  readonly pixels = new Int8Array(80 * 50).fill(-1);
  plot(x: number, y: number, ink: number) {
    if (x >= 0 && x < 80 && y >= 0 && y < 50) this.pixels[80 * y + x] = ink;
  }
  line(x: number, y: number, u: number, v: number, ink: number) {
    const steps = Math.max(Math.abs(x - u), Math.abs(y - v), 1);
    for (let n = 0; n <= steps; n++)
      this.plot(Math.round(x + ((u - x) * n) / steps), Math.round(y + ((v - y) * n) / steps), ink);
  }
  print(s: Screen) {
    for (let y = 0; y < 25; y++)
      for (let x = 0; x < 80; x++) {
        const i = y * 160 + x;
        const top = this.pixels[i],
          bottom = this.pixels[i + 80];
        if (top >= 0 || bottom >= 0) s.halves(x, y, Math.max(0, top), Math.max(0, bottom));
      }
  }
}

// Two different jersey colours keep the riders identifiable as the
// buildings, bridge and road pass at different speeds.
function rider(b: Sprite, x: number, y: number, age: number, rear: boolean) {
  for (let row = 0; row < 5; row++) b.line(x + 15, y + row, x + 23, y + row, 0);
  const jersey = rear ? 11 : 13,
    frame = rear ? 12 : 14;
  const spin = (age * 0.8 + x) / 4.5;
  const cadence = spin * 0.58;
  function stroke(a: number, c: number, u: number, v: number, ink: number) {
    b.line(x + a, y + c, x + u, y + v, ink);
  }
  for (const centre of [5, 22]) {
    for (let j = 0; j < 4; j++) {
      const a = spin + (j * Math.PI) / 2;
      stroke(centre, 16, centre + Math.round(4 * Math.cos(a)), 16 + Math.round(3 * Math.sin(a)), 1);
    }
    for (const d of [-1, 1]) {
      stroke(centre - 2, 16 + d * 4, centre + 2, 16 + d * 4, d < 0 ? 15 : 11);
      stroke(centre + d * 5, 15, centre + d * 5, 17, 11);
      for (const r of [-1, 1])
        stroke(centre + d * 3, 16 + r * 3, centre + d * 4, 16 + r * 2, r < 0 ? 15 : 11);
    }
  }
  const hip = 9;
  function leg(angle: number, far: boolean) {
    const footX = 13 + Math.round(2.5 * Math.cos(angle)),
      footY = 16 + Math.round(2 * Math.sin(angle));
    // Join two equal-length leg segments on the forward side of the pedal.
    const dx = footX - hip,
      dy = footY - 9;
    const bend = Math.sqrt(Math.max(0, 5.75 ** 2 / (dx * dx + dy * dy) - 0.25));
    const kneeX = hip + Math.round(dx / 2 + bend * dy),
      kneeY = 9 + Math.round(dy / 2 - bend * dx);
    stroke(13, 16, footX, footY, 7);
    stroke(hip, 9, kneeX, kneeY, far ? 1 : 9);
    stroke(hip + 1, 9, kneeX, kneeY - 1, far ? 1 : 9);
    stroke(kneeX, kneeY, footX, footY - 1, far ? 6 : 14);
    stroke(footX - 1, footY, footX + 1, footY, far ? 7 : 15);
  }
  leg(cadence + Math.PI, true);
  stroke(5, 16, 13, 16, frame);
  stroke(5, 16, 10, 10, frame);
  stroke(10, 10, 13, 16, frame);
  stroke(10, 10, 20, 10, frame);
  stroke(20, 10, 13, 16, frame);
  stroke(20, 10, 22, 16, frame);
  stroke(18, 9, 22, 9, 15);
  stroke(22, 9, 22, 10, 11);
  stroke(7, 9, 11, 9, 7);
  leg(cadence, false);
  // Helmet, visor, bent elbow and racing stripe.
  for (let i = 0; i < 3; i++) stroke(8 + i, 9, 15 + i, 4, jersey);
  stroke(9, 9, 16, 4, 15);
  stroke(16, 4, 18, 7, jersey);
  stroke(17, 4, 19, 7, jersey);
  stroke(18, 7, 21, 8, 14);
  stroke(17, 4, 18, 2, 6);
  stroke(18, 2, 21, 2, 14);
  stroke(19, 3, 21, 3, 14);
  stroke(16, 1, 22, 1, 15);
  stroke(17, 0, 20, 0, jersey);
  stroke(20, 2, 22, 2, 1);
}

function river(s: Screen, age: number) {
  for (let row = 0; row <= 9; row++) {
    const [fg, bg] = [
      [9, 0],
      [9, 0],
      [9, 0],
      [9, 1],
      [9, 1],
      [13, 1],
      [13, 5],
      [13, 5],
      [12, 5],
      [12, 5],
    ][row];
    const sky = [" ", " ", " ", "░", "▒", "░", "▒", "▓", "▒", "▓"][row];
    s.write(0, row, sky.repeat(80), fg, bg);
  }
  const sun = 40 + Math.floor(age / 80);
  for (const [j, w] of [4, 7, 9, 10, 10, 9, 8].entries()) {
    s.write(sun - w, j + 3, (j < 4 ? "█" : "▀").repeat(2 * w), j < 2 ? 15 : j < 5 ? 14 : 12, j < 4 ? 6 : 4);
  }
  for (let i = 0; i < 25; i++) {
    const x = (i * 13 + 9 + 80 - Math.floor(age / 14)) % 80;
    if (x < 77 && Math.abs(x - sun) > 11)
      s.write(x, 5 + (i % 4), "─".repeat(1 + (i % 3)), i % 2 ? 12 : 13, 5);
  }
  // The dome and the stepped tiers of the amphitheatre.
  const dome = 11 - Math.floor(age / 16);
  for (const [i, line] of [
    "       ▄",
    "     ▄█▓█▄",
    "   ▄█▓▒▓▓▓█▄",
    "  █▓▓▒░▓▒▓▓▓█",
    " ▀▀▀▀▀▀▀▀▀▀▀▀▀",
    "  ▓ ▓ ▓ ▓ ▓ ▓",
  ].entries()) {
    const left = line.trimStart();
    s.write(dome + line.length - left.length, 4 + i, left, i === 4 ? 13 : 1, i === 4 ? 1 : i === 5 ? 5 : 0);
  }
  const arena = 59 - Math.floor(age / 11);
  for (const [i, line] of [
    "▀▀▀▄▄▄▄",
    "█ █ █ █▀▀▀▄▄",
    "▀▀▀▀▀▀▀▀▀▀▀▀▀▀▄▄▄▄▄▄▄▄▄▄▄",
    "█ █ █ █ █ █ █ █ █ █ █ █ █",
    "▓ ▓ ▓ ▓ ▓ ▓ ▓ ▓ ▓ ▓ ▓ ▓ ▓",
  ].entries())
    s.write(arena, i + 5, line.slice(0, 80 - arena), i === 0 ? 12 : i === 2 ? 5 : 1, 0);
  for (let i = 0; i < 80; i++) {
    const x = i + Math.floor(age / 8);
    if ((i < dome + 2 || (i > dome + 12 && i < arena)) && Math.abs(i - sun) > 6) {
      s.write(i, 9, x % 7 === 0 ? "▓" : "▄", 1, 5);
      if (x % 11 === 0) s.write(i, 8, "▄", 1, 5);
    }
  }
  s.write(0, 10, "▀".repeat(80), 12);
  for (let x = 0; x < 80; x++) {
    const dx = Math.abs(((x + Math.floor(age / 5)) % 24) - 12);
    const top = dx < 5 ? 11 : dx < 9 ? 12 : 13;
    for (let y = top; y < 13; y++) {
      const distance = Math.abs(x - sun + Math.round(2 * Math.sin(age * 0.2 + y)));
      s.write(
        x,
        y,
        y === top ? "▄" : (x + age) % 7 < 2 ? "▒" : "░",
        distance < 4 ? 14 : distance < 9 ? 13 : 9,
        y === top ? 0 : 1,
      );
    }
  }
  s.write(0, 13, "─".repeat(80), 1);
  for (let y = 14; y < 23; y++) s.write(0, y, (y === 18 ? "▄" : y === 21 ? "▓" : "▒").repeat(80), 1);
  s.write(0, 17, "─".repeat(80), 5, 1);
  s.write(0, 23, "─".repeat(80), 1);
  for (let i = 0; i < 80; i++) {
    const x = i + Math.floor(age * 0.8);
    if (x % 18 < 5) s.write(i, 22, "─", 9);
    if (x % 12 < 6) s.write(i, 23, "▀", 13, 1);
    if (x % 15 === 0) s.write(i, 24, "/", 3);
  }
  s.write(5, 1, "░▒▓ SUNDAY  08:00   ▓▒░", 14);
  s.write(64, 1, " ROME ", 15, 1);
}

export function ridePage(age: number) {
  const s = new Screen();
  river(s, age);
  const bikes = new Sprite();
  const entry = Math.round(10 * (1 - smooth(age / 35)));
  rider(bikes, 43 - entry + Math.round(age * 0.045), 24, age, false);
  rider(bikes, 4 - entry + Math.round(age * 0.065), 25, age, true);
  bikes.print(s);
  return s;
}

export function sunday(t: Terminal, age: number) {
  const s = ridePage(age);
  s.draw(t);
  if (age < start.freeze - start.sunday - 16) s.cursor(t, 23, 1, age);
}
