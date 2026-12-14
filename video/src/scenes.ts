import { wheel, blinds } from "./transitions";
import { sunday } from "./rome";
import { dial, login, macro } from "./connection";
import { ride } from "./ride";
import { Terminal, ink as c } from "./terminal";
import { jump } from "./jump";
import { start, clamp, selection } from "./timeline";

import { bytesPerFrame, cellW, cellH, colors } from "./vga";
import { mainMenu, welcome } from "./splash";
const board = welcome();
function splash(t: Terminal, age: number) {
  if (board.draw(t, 1, age + 1))
    board.cursor(t, 48, 19, age + 1 - Math.ceil(board.stream().bytes.length / bytesPerFrame));
}

const options = mainMenu();
const highlight = mainMenu(true);
const marketplace = mainMenu(true, true);
function menu(t: Terminal, age: number) {
  const chosen = t.frame >= selection.M;
  const screen = chosen ? marketplace : age >= 55 ? highlight : options;
  const z = 1.76;
  if (screen.draw(t, z, age >= 55 ? Infinity : age + 1))
    screen.cursor(t, chosen ? 34 : 33, 17, chosen ? -1 : age, z);
}
export function scene(t: Terminal) {
  t.block(0, 0, 360, 270, t.frame < 8 || t.frame >= start.freeze ? c.black : colors[0]);
  if (t.frame >= start.end - 10) return macro(t, (t.frame - start.end + 10) / 9);
  const morning = t.frame - start.sunday;
  if (t.frame >= start.freeze) {
    jump(t, t.frame - start.freeze);
    return 1;
  }
  const end = t.frame - start.freeze;
  if (end >= -16) {
    sunday(t, morning);
    blinds(t, end, () => jump(t, end));
    const move = clamp((end + 16) / 15);
    const col = Math.round(23 + 16 * move),
      row = Math.round(1 + 11 * move);
    t.cursor(col * cellW, row * cellH + 4, -1, cellW);
  } else if (morning >= 14) sunday(t, morning);
  else if (morning >= -9) {
    ride(t);
    wheel(t, morning, () => sunday(t, morning));
  } else if (t.frame >= start.market) ride(t);
  else if (t.frame >= start.menu) menu(t, t.frame - start.menu);
  else if (t.frame >= start.login) login(t, t.frame - start.login);
  else if (t.frame >= start.splash) splash(t, t.frame - start.splash);
  else return dial(t, t.frame);
  return 1;
}
