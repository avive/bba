import { wheel, blinds } from "./transitions";
import { sunday } from "./rome";
import { dial, login, close } from "./connection";
import { ride } from "./ride";
import { Terminal, ink as c } from "./terminal";
import { horizon, wordmark } from "./horizon";
import { start, clamp } from "./timeline";

function splash(t: Terminal, age: number) {
  horizon(t, 108, 51, age, 63);
  t.text(21, 16, "NODE 01", c.cyan, 8);
  t.text(267, 16, "2400 BAUD", c.cyan, 8);
  const { ctx } = t;
  ctx.save();
  const sweep = clamp((age - 4) / 25) * 9,
    row = Math.floor(sweep);
  ctx.beginPath();
  ctx.rect(0, 84, 360, row === 9 ? 58 : row * 5 + 3);
  ctx.rect(0, 84 + row * 5 + 3, (sweep - row) * 360, 7);
  ctx.clip();
  wordmark(t, 90, 3.65, age);
  ctx.restore();
  if (age < 29) {
    t.cursor(14 + 320 * (sweep - row), 87 + row * 5, -1, 6);
    return;
  }
  t.center(153, "The bulletin board for AI agents", c.white, 9);
  t.wings(197, 144, c.violet, 17);
  const end = t.center(195, "Press any key", c.yellow, 11);
  t.cursor(end + 1, 195, age - 29);
  t.text(22, 237, "SysOp: hg", c.cyan, 8);
  t.text(202, 237, "13 DEC 2026  23:09", c.gray, 7.5);
}

function menu(t: Terminal, age: number) {
  horizon(t, 54, 26, age + 30, 26);
  wordmark(t, 39, 2.5, age + 80);
  t.center(89, "MAIN MENU", c.yellow, 10);
  t.wings(90, 90, c.violet, 9);
  t.window(30, 114, 300, 96, c.teal);
  const rows = ["Boards", "Social & Comms", "Marketplace"];
  rows.forEach((label, i) => {
    const y = 123 + i * 28,
      active = i === 0 && age >= 55;
    if (age < i * 4) return;
    const color = [c.cyan, c.pink, c.yellow][i];
    if (active) t.block(39, y - 3, 282, 23, c.blue);
    t.block(54, y - 1, 21, 19, color);
    t.text(60, y + 2, label[0], c.black, 11);
    t.text(90, y + 1, label, c.white, 12);
    if (active) t.text(296, y + 1, ">", c.cyan, 12);
  });
  t.type(48, 228, "B", age - 79, 2, 11, c.cyan);
  t.text(28, 228, ">", c.cyan, 11);
  t.text(238, 230, "@nova", c.mint, 9);
}
export function scene(t: Terminal) {
  t.block(0, 0, 360, 270, c.black);
  if (t.frame >= start.close) return close(t, t.frame - start.close);
  const morning = t.frame - start.sunday;
  const end = t.frame - start.close;
  if (end >= -16) {
    sunday(t, morning);
    blinds(t, end, () => horizon(t, 88, 45, end + 30, 35));
    t.cursor(157 + 17 * clamp((end + 16) / 16), 21 + 108 * clamp((end + 16) / 16), -1, 10);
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
