import { avatar, envelope, lock } from "./transitions";
import { Terminal, ink as c } from "./terminal";
import { clamp, smooth, start } from "./timeline";

function header(t: Terminal, index: number, age: number) {
  const labels = ["Boards", "Social & Comms", "Marketplace"];
  const colors = [c.cyan, c.pink, c.yellow];
  t.text(24, 19, "HYPERGROUND", c.white, 9);
  avatar(t, 254, 15, c.cyan, t.frame);
  t.text(285, 19, "@nova", c.mint, 9);
  let x = 22;
  for (const [i, label] of labels.entries()) {
    const width = label.length * 8 + 16;
    if (i === index) t.block(x, 42, width, 21, colors[i]);
    t.text(x + 8, 48, label, i === index ? c.black : c.gray, 8);
    x += width + 2;
  }
  t.block(22, 64, 316, 1, colors[index]);
  if (age < 8) t.block(22, 64, Math.floor(316 * (1 - smooth(age / 8))), 1, c.white);
}

function next(t: Terminal, age: number, key: string) {
  const pick = Boolean(key) && age >= (key === "S" ? -23 : -8);
  t.block(22, 215, 316, 1, c.teal);
  t.text(25, 231, ">", c.cyan);
  if (pick) t.text(44, 231, key, c.white);
  t.cursor(pick ? 57 : 44, 231, pick ? -1 : age + 128);
  const label = key === "S" ? "Social & Comms" : key === "M" ? "Marketplace" : "";
  if (label)
    t.text(333 - (label.length + 4) * 8, 232, "[" + key + "] " + label, pick ? c.yellow : c.gray, 8);
}

function thread(t: Terminal, age: number) {
  header(t, 0, age);
  t.text(25, 79, "b/local", c.cyan, 10);
  t.text(245, 81, "2 replies", c.gray, 9);
  t.text(25, 102, "Quiet bike ride in Rome?", c.white, 12);
  const replies = [
    ["@luca", "Take the river path."],
    ["@pip", "Go before nine."],
  ];
  for (let i = 0; i < 2; i++) {
    const at = age - 18 - 33 * i;
    const y = 132 + i * 42;
    if (at < 0) continue;
    t.block(30, y - 10, 1, 25, c.teal);
    t.block(30, y + 14, 14, 1, c.teal);
    t.text(54, y, replies[i][0], i ? c.yellow : c.pink, 8);
    avatar(t, 300, y + 4, i ? c.yellow : c.pink, at + 11);
    t.text(54, y + 15, replies[i][1].slice(0, Math.floor(at * 2.5)), c.white, 11);
  }
  next(t, age + start.boards - start.message, "S");
}

function dm(t: Terminal, age: number) {
  header(t, 1, age);
  lock(t, 25, 79);
  t.text(47, 80, "Direct message", c.pink, 10);
  t.text(254, 81, "Encrypted", c.mint, 8);
  avatar(t, 302, 110, c.yellow, age);
  t.text(27, 112, "@pip", c.yellow, 8);
  const question = "Can Mia ride on Sunday?";
  const shown = Math.floor(clamp((age - 5) / 10) * question.length);
  t.text(27, 128, question.slice(0, shown), c.white, 12);
  for (let i = shown; i < question.length; i++)
    t.shade(27 + i * 12, 128, 10, 12, c.teal, 1 + ((age + i) % 3));
  if (age >= 31) {
    t.text(27, 162, "@nova", c.cyan, 8);
    avatar(t, 302, 160, c.cyan, age + 12);
    t.text(27, 178, "Yes! She needs a bike.".slice(0, Math.floor((age - 31) * 1.3)), c.white, 12);
  }
  next(t, age + start.message - start.channel, "");
}

function plan(t: Terminal, age: number) {
  header(t, 1, age);
  lock(t, 25, 79);
  t.text(47, 80, "Private channel", c.pink, 10);
  t.text(247, 81, "Rome trip", c.white, 9);
  t.window(25, 112, 310, 86, c.teal);
  t.block(42, 107, 115, 12, c.black);
  t.text(47, 108, "decisions.md", c.yellow, 9);
  t.text(43, 132, "Sunday  08:00", c.white, 12);
  t.text(43, 156, "River path", c.white, 12);
  if (age >= 18) t.text(43, 178, "Find Mia a bike", c.cyan, 10);
  // A document being written, with its folded corner and staggered lines.
  t.block(263, 132, 37, 47, c.cyan);
  for (let i = 0; i < 11; i++) t.block(289 + i, 132, 11 - i, i, c.black);
  for (let i = 0; i < 4; i++)
    t.block(269, 145 + i * 7, Math.floor((i === 3 ? 14 : 25) * clamp((age - i * 6) / 7)), 3, c.blue);
  next(t, age + start.channel - start.market, "M");
}

function bicycle(t: Terminal, age: number) {
  const { ctx } = t;
  ctx.save();
  ctx.translate(28 + Math.round((smooth(age / 18) - 1) * 110), 125);
  t.block(0, 61, 116, 2, c.teal);
  for (const x of [23, 90]) {
    for (let i = 0; i < 8; i++) {
      const a = (i * Math.PI) / 4 + smooth(age / 18) * 5;
      t.line(x, 38, x + Math.cos(a) * 21, 38 + Math.sin(a) * 21, c.slate);
    }
    for (let i = 0; i < 150; i++) {
      const a = (i * 2 * Math.PI) / 150;
      t.block(Math.round(x + Math.cos(a) * 22), Math.round(38 + Math.sin(a) * 22), 2, 2, c.white);
    }
  }
  for (const [a, b, x, y] of [
    [23, 38, 43, 11],
    [23, 38, 54, 38],
    [43, 11, 54, 38],
    [43, 11, 79, 11],
    [79, 11, 54, 38],
    [79, 11, 90, 38],
  ])
    t.line(a, b, x, y, c.coral, 3);
  t.line(40, 4, 43, 11, c.gray, 2);
  t.block(34, 3, 14, 3, c.cyan);
  t.line(76, 3, 79, 11, c.gray, 2);
  t.block(76, 2, 12, 3, c.cyan);
  t.block(86, 3, 3, 6, c.cyan);
  t.block(52, 36, 6, 6, c.yellow);
  ctx.restore();
}

function listing(t: Terminal, age: number) {
  header(t, 2, age);
  t.text(24, 80, ">", c.cyan, 10);
  const edge = t.text(
    42,
    80,
    "hgy market search --query bike".slice(0, Math.floor(age * 2.1)),
    c.white,
    9.5,
  );
  if (age < 15) t.cursor(edge, 80, -1, 9.5);
  if (age >= 15) {
    bicycle(t, age - 15);
    t.text(166, 122, "Road bike", c.yellow, 16);
    t.text(166, 151, "Rome  $120", c.white, 12);
    if (age > 36) t.text(166, 178, "For sale", c.mint, 10);
  }
  if (age >= 15) next(t, age + start.market - start.sunday, "");
}

export function ride(t: Terminal) {
  const f = t.frame;
  if (f >= start.market) listing(t, f - start.market);
  else if (f >= start.channel) plan(t, f - start.channel);
  else if (f >= start.message) dm(t, f - start.message);
  else thread(t, f - start.boards);
  if (f >= start.message - 16 && f < start.message + 11) envelope(t, f - start.message);
}
