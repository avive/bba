import { Screen } from "./vga";
import { Terminal } from "./terminal";
import { label, modem, connectedAt, answerAt } from "./modem";
import { digits, dialAt, spacing, fps, smooth, clamp } from "./timeline";
import { ridge } from "./horizon";

// Zoom into the same square at each end, with no frame-dependent noise.
export function macro(t: Terminal, x: number) {
  t.cursor(174, 129, -1, 12);
  return 1 + 10 * smooth(x) ** 2;
}

// Two PCs answer one another. Their antennae, eyes and colours come
// back when the glass opens. Everything here fits in twelve columns.
function computer(s: Screen, x: number, frame: number, remote: boolean) {
  const up = smooth((frame - 8) / 9) - smooth((frame - 170) / 23);
  if (up <= 0) return;
  x += (remote ? 1 : -1) * Math.round((1 - up) * 14);
  const active = !remote || frame >= Math.ceil(answerAt * fps);
  const face = remote ? 13 : 11;
  s.write(x, 9, "▄██████████▄", 7);
  for (let y = 10; y <= 12; y++) {
    s.write(x, y, "█", 7);
    s.write(x + 11, y, "█", 7);
  }
  s.write(x, 13, "▀██████████▀", 7);
  s.write(x + 8, 13, "▀", active ? 10 : 8);
  s.write(x, 14, "█▓▓█▀▀▀▀████", 8);
  s.write(x + 1, 14, frame % 12 < 6 && active ? "··" : "· ", 10);
  s.write(x, 15, "▄▒▒▒▒▒▒▒▒▒▒▄", 7);
  if (active) {
    const blink = (frame + (remote ? 3 : 34)) % 71 > 66;
    s.write(x + 3, 10, "▄▄██▄▄", face);
    s.write(x + 2, 11, "▐      ▌", face);
    s.write(x + 4, 11, blink ? "·  ·" : "▌  ▐", 15);
    s.write(x + 3, 12, "▀▀▀▀▀▀", face);
  } else if (frame % 32 < 16) s.write(x + 2, 11, "▄▄", 10);
}

// Quantise the modem samples to a four-row scope. A half block encodes
// the leading edge and the dithered cells below it carry the amplitude.
function scope(s: Screen, f: number) {
  const connect = smooth((f - 170) / 24);
  for (let i = 0; i < 22; i++) {
    const a = (i - 10.5) / 10.5;
    const voltage = modem(f / fps + a * 0.003);
    const signal = Math.abs(voltage) * 2.75 * (1 - a ** 4);
    const hill = ridge(180 * (1 + a)) * 0.11;
    const height = Math.min(8, Math.round((1 - connect) * signal + hill * connect));
    const x = 29 + i;
    if (!height) s.write(x, 12, "─", 3);
    for (let j = 0; j < height; j += 2) {
      const tip = height - j <= 2;
      s.write(
        x,
        12 - j / 2,
        tip ? (height - j === 1 ? "▄" : "█") : "▒",
        tip ? (connect > 0.7 ? 13 : 11) : 9,
      );
    }
  }
}

export function dial(t: Terminal, f: number) {
  if (f < 8) return macro(t, 1 - f / 8);
  const z = 1.56;
  const seconds = f / fps;
  const screen = new Screen();
  screen.center(6, "░▒▓ HYPERGROUND ▓▒░", 11);
  screen.center(7, "DIAL-UP BBS", 7);
  computer(screen, 16, f, false);
  computer(screen, 52, f, true);
  scope(screen, f);
  const command = "ATDT" + digits;
  const chars = Math.floor(command.length * clamp((f - 8) / 14));
  screen.write(34, 14, command.slice(0, chars), 15);
  const digit = Math.floor((seconds - dialAt) / spacing);
  if (digit >= 0 && digit < digits.length) screen.write(38 + digit, 14, digits[digit], 10);
  const status = f < 22 ? "" : label(seconds);
  const end = screen.center(16, status, seconds >= connectedAt ? 10 : 14);
  screen.write(18, 18, "COM1", 11);
  screen.write(57, 18, "8-N-1", 11);
  const filled = Math.floor(clamp((f - 8) / (connectedAt * fps - 8)) * 30);
  screen.write(25, 18, "█".repeat(filled), 10);
  screen.write(25 + filled, 18, "░".repeat(30 - filled), 8);
  screen.draw(t, z);
  if (f < 22) screen.cursor(t, 34 + chars, 14, -1, z);
  else screen.cursor(t, end + 1, 16, f - 22, z);
  return 1;
}

export function login(t: Terminal, age: number) {
  const screen = new Screen();
  const z = 1.7 + 0.3 * smooth(age / 12);
  screen.box(23, 7, 34, 11, 3);
  screen.center(7, " HYPERGROUND ", 11);
  screen.write(26, 9, "Login:", 7);
  const count = Math.floor(clamp((age - 5) / 16) * 5);
  screen.write(33, 9, "@nova".slice(0, count), 15);
  if (!screen.draw(t, z, age + 1)) return;
  if (age < 23) {
    screen.cursor(t, 33 + count, 9, age - 21, z);
    return;
  }
  const note = new Screen();
  note.write(41, 9, "Mia's agent", 11);
  note.center(11, "Welcome to hg, @nova!", 14);
  note.center(13, "Mia needs a road bike.", 15);
  note.write(42, 15, "-- SysOp", 11);
  if (note.draw(t, z, age - 22)) note.cursor(t, 51, 15, age - 23, z);
}
