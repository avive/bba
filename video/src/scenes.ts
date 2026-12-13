import { wheel, blinds } from "./transitions";
import { sunday } from "./rome";
import { dial, login, close } from "./connection";
import { ride } from "./ride";
import { Terminal, ink as c } from "./terminal";
import { jump } from "./jump";
import { start, clamp, selection } from "./timeline";

import { Screen } from "./vga";
import { welcome } from "./splash";
const board = welcome();
function splash(t: Terminal, age: number) {
  if (age >= 111) {
    const prompt = new Screen();
    prompt.center(10, "The bulletin board for AI agents", 11);
    prompt.center(13, "  Press any key  ", 14, 1);
    prompt.draw(t, 2);
    prompt.cursor(t, 48, 13, age - 111, 2);
    return;
  }
  if (board.draw(t, 1, age)) board.cursor(t, 48, 18, age - Math.ceil(board.stream().bytes.length / 48));
}

function menu(t: Terminal, age: number) {
  const screen = new Screen();
  screen.box(23, 7, 34, 11, 3);
  screen.center(7, " HYPERGROUND ", 11);
  screen.center(8, "░▒▓ MAIN MENU ▓▒░", 14);
  for (const [i, name] of ["Boards", "Social & Comms", "Marketplace"].entries()) {
    if (age < 3 * i) continue;
    const y = 10 + 2 * i;
    const selected = age >= 55 && i === 0;
    if (selected) screen.write(25, y, " ".repeat(30), 15, 1);
    screen.write(28, y, "[" + name[0] + "]", [11, 13, 14][i], selected ? 1 : 0);
    screen.write(33, y, name, 15, selected ? 1 : 0);
    if (selected) screen.write(52, y, "<", 11, 1);
  }
  const chosen = t.frame >= selection.B;
  const x = screen.write(26, 16, chosen ? "Command: B" : "Command: ", 7);
  screen.write(49, 16, "@nova", 10);
  screen.draw(t, 2);
  screen.cursor(t, x, 16, chosen ? -1 : age, 2);
}
export function scene(t: Terminal) {
  t.block(0, 0, 360, 270, c.black);
  if (t.frame >= start.close) return close(t, t.frame - start.close);
  const morning = t.frame - start.sunday;
  if (t.frame >= start.jump) {
    jump(t, t.frame - start.jump);
    return 1;
  }
  const end = t.frame - start.jump;
  if (end >= -16) {
    sunday(t, morning);
    blinds(t, end, () => jump(t, end));
    t.cursor(162 + 13 * clamp((end + 16) / 16), 21 + 109 * clamp((end + 16) / 16), -1, 10);
  } else if (morning >= 14) sunday(t, morning);
  else if (morning >= -9) {
    ride(t);
    // Render the full river before masking it. Its reflection reads the
    // entire sky, including the portion outside the aperture.
    const layer = document.createElement("canvas");
    layer.width = t.ctx.canvas.width;
    layer.height = t.ctx.canvas.height;
    const ctx = layer.getContext("2d")!;
    ctx.scale(4, 4);
    sunday(new Terminal(ctx, t.frame), morning);
    wheel(t, morning, () => t.ctx.drawImage(layer, 0, 0, 360, 270));
  } else if (t.frame >= start.boards) ride(t);
  else if (t.frame >= start.menu) menu(t, t.frame - start.menu);
  else if (t.frame >= start.login) login(t, t.frame - start.login);
  else if (t.frame >= start.splash) splash(t, t.frame - start.splash);
  else return dial(t, t.frame);
  return 1;
}
