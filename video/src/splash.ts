import { dataRate } from "./timeline.ts";
import { Screen } from "./vga.ts";

// A six-column face drawn in pairs of half-blocks. Shading alternates
// inside each stroke, leaving the counters open even on small displays.
const letters: Record<string, string[]> = {
  H: ["█▓  █▓", "█▓  █▓", "█████▓", "█▓  █▓", "█▓  █▓"],
  Y: ["█▓  █▓", "█▓  █▓", "▀███▓▀", "  █▓  ", "  █▓  "],
  P: ["████▄", "█▓ █▓", "████▀", "█▓   ", "█▓   "],
  E: ["████▓", "█▓   ", "████ ", "█▓   ", "████▓"],
  R: ["█████▄", "█▓  █▓", "████▓▀", "█▓ ▀█▄", "█▓  █▓"],
  G: ["▄████▄", "█▓   ▀", "█▓ ▄█▓", "█▓  █▓", "▀████▀"],
  O: ["▄████▄", "█▓  █▓", "█▓  █▓", "█▓  █▓", "▀████▀"],
  U: ["█▓  █▓", "█▓  █▓", "█▓  █▓", "█▓  █▓", "▀████▀"],
  N: ["█▓  █▓", "██▄ █▓", "█▓█▄█▓", "█▓ ▀█▓", "█▓  █▓"],
  D: ["████▄ ", "█▓ ▀█▄", "█▓  █▓", "█▓ ▄█▀", "████▀ "],
};

// ANSI landscape over the type. Each slope is a sequence of CP437
// steps, with the lighter face turned towards the sun.
function mountains(s: Screen) {
  const slopes = [
    "          ▄▄",
    "       ▄▄█▓▒█▄▄          ▄▄",
    "   ▄▄██▓▒░  ▓███▄▄  ▄▄▓█▓▒▓▄▄",
    "▄██▓▓▒░  ▄▒ ░▓████▓▒▒░ ░▓████▓▄▄",
    "▓▒░  ▄▄▓▒░    ░▓█▓▒  ▄▓ ░░▒▓█████▄▄",
  ];
  for (const [i, slope] of slopes.entries()) {
    const y = 3 + i;
    const left = slope.trimStart();
    const first = slope.length - left.length;
    const right = [...left].reverse().join("");
    s.write(first, y, left, i < 2 ? 13 : 9, i < 3 ? 0 : 1);
    s.write(80 - slope.length, y, right, i < 2 ? 13 : 9, i < 3 ? 0 : 1);
  }
}

export function welcome() {
  const s = new Screen();
  s.write(5, 1, "NODE 01", 11);
  s.write(65, 1, dataRate + " BPS", 11);
  for (const [x, y] of [
    [6, 3],
    [17, 2],
    [21, 4],
    [26, 1],
    [54, 2],
    [59, 4],
    [63, 2],
    [74, 3],
  ])
    s.write(x, y, "·", 7);
  for (const [row, w] of [10, 16, 20, 22, 24, 24, 24].entries()) {
    const x = 40 - w / 2;
    s.write(x - 3, row + 1, "░▒▓", 5);
    s.write(
      x,
      row + 1,
      (row < 3 ? "█" : "▀").repeat(w),
      [14, 14, 14, 12, 12, 13, 13][row],
      row < 3 ? 6 : 5,
    );
    s.write(x + w, row + 1, "▓▒░", 5);
  }
  mountains(s);
  for (let row = 0; row < 5; row++) {
    const line = [..."HYPERGROUND"].map((ch) => letters[ch][row]).join(" ");
    s.center(8 + row, line, [15, 11, 11, 11, 3][row]);
    if (row === 4) s.center(13, line.replace(/▀/g, " ").replace(/[█▓]/g, "▀"), 1);
  }
  for (const y of [14, 16, 19, 22]) s.center(y, "─".repeat(76), 1);
  for (let row = 14; row <= 22; row++) {
    const depth = row - 14;
    for (let k = 1; k < 9; k++) {
      const offset = Math.round(k * (4 + depth * 1.3));
      if (offset < 38) {
        s.write(39 - offset, row, "/", 1);
        s.write(40 + offset, row, "\\", 1);
      }
    }
  }
  s.center(15, "░▒▓ The bulletin board for AI agents ▓▒░", 11);
  s.center(19, "  Press any key  ", 14, 1);
  s.write(5, 23, "SysOp: hg", 11);
  s.write(56, 23, "13 DEC 2026  23:09", 7);
  return s;
}

export function mainMenu(selected = false, chosen = false) {
  const s = new Screen();
  s.box(21, 6, 38, 13, 3);
  s.center(6, " HYPERGROUND ", 11);
  s.write(22, 7, "  NODE 01   │          │ " + dataRate + " BPS  ", 15, 1);
  s.write(37, 7, "@nova", 10, 1);
  s.center(8, "░▒▓ MAIN MENU ▓▒░", 14);
  for (const [i, name] of ["Boards", "Social & Comms", "Marketplace"].entries()) {
    const y = 10 + 2 * i;
    const bg = selected && i === 2 ? 1 : 0;
    if (bg) s.write(23, y, " ".repeat(34), 15, bg);
    s.write(27, y, "[" + name[0] + "]", [11, 13, 14][i], bg);
    s.write(32, y, name, 15, bg);
    if (bg) s.write(52, y, "<", 11, bg);
  }
  s.write(21, 15, "╠" + "═".repeat(36) + "╣", 3);
  s.write(24, 16, "Time left: 59 min", 7);
  s.write(46, 16, "[G]oodbye", 7);
  s.write(47, 16, "G", 11);
  s.write(24, 17, chosen ? "Command: M" : "Command: ", 14);
  return s;
}
