// Atoshi's Treasure. The harbor is a local illustration of the published
// rules. The sample crew never reads or writes player or wallet data.
(() => {
  const stage = document.querySelector(".case");
  const screen = stage.querySelector(".night");
  const surface = screen.getContext("2d", { alpha: false });
  const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
  const toggle = stage.querySelector(".motion");
  const lock = document.querySelector(".lock-screen");
  const counter = document.querySelector(".counter");
  const reset = document.querySelector(".reset");
  const houses = document.querySelector(".houses");
  const names = ["Tramontana", "Greco", "Levante", "Scirocco", "Ostro", "Libeccio", "Ponente", "Maestro"];
  const colors = ["#63efd2", "#ff9363", "#ffcc59", "#75c9ff", "#e9adfa", "#96dd86", "#ef8692", "#b8b6ff"];
  const deep = "#050b21",
    shade = "#0a1936",
    navy = "#13294c",
    steel = "#406383",
    gray = "#78a4bb",
    ice = "#a9fff0",
    mint = "#51e8c9",
    gold = "#ffb556",
    sun = "#ffe584",
    cream = "#fff9e5",
    orange = "#f47527",
    rust = "#9f4323",
    red = "#ff6550";
  const { sin, cos, round, abs } = Math;
  const ease = (x) => Math.max(0, Math.min(1, x));
  const pressed = new Set();
  let running = !motion.matches,
    visible = true,
    seconds = 1.45,
    raf = 0,
    previous = 0;
  let look = 0,
    target = 0,
    world,
    sky,
    shore,
    actors;
  function random(seed) {
    return () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return seed / 4294967296;
    };
  }
  function layer(w, h) {
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    return canvas.getContext("2d");
  }
  // Hard-edged geometry on the text screen's pixel grid.
  function box(c, x, y, w, h, color) {
    c.fillStyle = color;
    c.fillRect(round(x), round(y), round(w), round(h));
  }
  function line(c, x, y, a, b, color, size = 1) {
    const n = Math.ceil(Math.max(1, abs(a - x), abs(b - y)));
    for (let i = 0; i <= n; i++) box(c, x + ((a - x) * i) / n, y + ((b - y) * i) / n, size, size, color);
  }
  function oval(c, x, y, rx, ry, color) {
    for (let j = -ry; j <= ry; j++) {
      const width = round(rx * Math.sqrt(1 - (j / ry) ** 2));
      box(c, x - width, y + j, 2 * width + 1, 1, color);
    }
  }
  function stone(c, x, y, w, h, n, color) {
    box(c, x + n, y, w - 2 * n, h, color);
    box(c, x, y + n, w, h - 2 * n, color);
    if (n > 1) box(c, x + 1, y + 1, w - 2, h - 2, color);
  }
  function glow(c, x, y, r, color, alpha) {
    const g = c.createRadialGradient(x, y, 0, x, y, r);
    g.addColorStop(0, color);
    g.addColorStop(0.32, color + "6a");
    g.addColorStop(1, color + "00");
    c.save();
    c.globalCompositeOperation = "lighter";
    c.globalAlpha *= alpha;
    c.fillStyle = g;
    c.fillRect(x - r, y - r, r * 2, r * 2);
    c.restore();
  }
  function star(c, x, y, t, color) {
    const r = round(2 * Math.max(0, cos(t)) ** 10);
    if (!r) return;
    box(c, x - r, y, r * 2 + 1, 1, color);
    box(c, x, y - r - 1, 1, r * 2 + 3, color);
    box(c, x, y, 1, 1, cream);
  }
  function cable(c, x, y, X, Y, dip, col) {
    const len = abs(X - x);
    for (let n = 0; n <= len; n++) {
      const u = n / len;
      box(c, x + (X - x) * u, y + (Y - y) * u + 4 * u * (1 - u) * dip, 1, 1, col);
    }
  }
  function moon(c, x, y, r) {
    const rand = random(77);
    glow(c, x, y, r * 3.2, "#278ac4", 0.35);
    for (let j = -r; j <= r; j++)
      for (let i = -r; i <= r; i++) {
        const a = i / r,
          b = j / r,
          s = a * a + b * b;
        if (s > 1) continue;
        let k = 0.57 * Math.sqrt(1 - s) - 0.79 * a - 0.44 * b + (rand() - 0.5) * 0.099;
        for (const [u, v, d] of [
          [-0.44, -0.45, 0.17],
          [-0.45, 0.1, 0.27],
          [-0.17, 0.04, 0.19],
          [0.35, -0.58, 0.15],
          [0.25, 0.48, 0.18],
          [-0.53, -0.24, 0.1],
        ]) {
          if ((a - u) ** 2 + (b - v) ** 2 < d * d) k -= 0.23;
        }
        box(
          c,
          x + i,
          y + j,
          1,
          1,
          k > 0.76
            ? cream
            : k > 0.52
              ? "#ffe094"
              : k > 0.25
                ? gold
                : k > 0.04
                  ? "#de7341"
                  : s > 0.9
                    ? "#985544"
                    : k > -0.14
                      ? "#51344c"
                      : "#18284b",
        );
      }
  }
  function town(v) {
    const { w, h, sea, small, clear } = v,
      c = layer(w, h),
      rand = random(9938);
    const grad = c.createLinearGradient(0, 0, 0, sea);
    for (const [at, col] of [
      [0, "#030920"],
      [0.4, "#091838"],
      [0.72, "#133958"],
      [0.92, "#1a7181"],
      [1, "#55beb0"],
    ])
      grad.addColorStop(at, col);
    c.fillStyle = grad;
    c.fillRect(0, 0, w, h);
    for (let i = 0; i < w * sea * 0.014; i++) {
      const x = rand() * w,
        y = rand() * sea;
      if (abs(x / w - 0.5) < (small ? 0.49 : 0.36) && y > 12 && y < clear) continue;
      const n = rand();
      box(c, x, y, 1, 1, n > 0.94 ? cream : n > 0.72 ? "#6ea9c5" : n > 0.26 ? "#2a4b74" : "#1b375e");
      if (n > 0.989) star(c, x, y, 0.35, ice);
    }
    const mX = round(small ? w * 0.095 : w * 0.088),
      mY = round(small ? 25 : h * 0.21);
    moon(c, mX, mY, small ? 12 : Math.min(22, round(w * 0.042)));
    // Curves of low coastal cloud frame the clear central title.
    for (let i = 0; i < 22; i++) {
      const left = i % 2;
      const x = left ? rand() * 0.24 * w : (1 - rand() * 0.24) * w,
        y = sea - 30 - rand() * 70;
      c.globalAlpha = 0.17 + rand() * 0.27;
      for (let j = 0; j < 13; j++) {
        const drift = rand() - 0.5;
        const size = (0.27 - drift * drift) * rand() * 28 + 1;
        box(c, x + drift * 62, y - size, 18, size, "#367e98");
        box(c, x + drift * 62, y - size, 11, 1, "#3bacbb");
      }
      box(c, x - 34, y + 2, 67, 1, "#4288a9");
    }
    c.globalAlpha = 1;
    for (let band = 0; band < 3; band++) {
      let x = -5;
      const base = ["#1c6679", "#134362", "#0b2446"][band];
      const wall = ["#205371", "#113856", "#0a1935"][band];
      const edge = ["#439daa", "#197b90", "#285376"][band];
      while (x < w) {
        const a = round(5 + rand() * (5 + band * 5)),
          side = round(0.28 * a);
        const height = round(5 + rand() * (17 + 50 * abs(x / w - 0.5)) * (1.2 - band * 0.2));
        const y = sea - height;
        box(c, x, y, a, height, base);
        box(c, x, y, side, height, wall);
        box(c, x + side, y, a - side, 1, edge);
        if (rand() > 0.5) {
          const stem = round(rand() * 13) + 4;
          box(c, x + 1, y - 3, a - 3, 3, base);
          box(c, x + 3, y - stem, 1, stem, wall);
          box(c, x + 3, y - stem, 1, 1, rand() > 0.34 ? gold : ice);
        }
        const window = rand() > 0.45 ? gold : mint;
        for (let j = 2; j < height - 2; j += 3)
          for (let k = side + 1; k < a - 1; k += 2) {
            if (rand() < 0.41) box(c, x + k, y + j, 1, rand() > 0.8 ? 2 : 1, rand() > 0.33 ? edge : window);
          }
        x += a + round(rand() * 2) - 1;
      }
    }
    const water = c.createLinearGradient(0, sea, 0, h);
    water.addColorStop(0, "#175574");
    water.addColorStop(0.44, "#092743");
    water.addColorStop(1, deep);
    c.fillStyle = water;
    c.fillRect(0, sea, w, h - sea);
    for (let j = 0; j < w; j += 2) {
      const hue = rand() < 0.4 ? gold : ice;
      for (let i = 0; i < 11; i++) {
        c.globalAlpha = rand() * 0.52;
        box(c, j + (rand() - 0.5) * i, sea + rand() ** 2 * 28, rand() * 3, 1, hue);
      }
    }
    c.globalAlpha = 1;
    return c.canvas;
  }

  function outcrop(c, x, y, r, bottom) {
    const rand = random(x + 982);
    oval(c, x, y, r, 6, deep);
    for (let row = y; row < bottom; row += 6) {
      const width = round(r - (row - y) * 0.36);
      for (let i = x - width; i < x + width; ) {
        const tile = round(6 + rand() * 16);
        const w = Math.min(tile, x + width - i);
        box(c, i, row, w, 6, deep);
        box(c, i + 1, row, w - 1, 5, rand() > 0.52 ? "#142a49" : "#10203c");
        box(c, i + 1, row, w - 1, 1, rand() > 0.5 ? "#204563" : "#1a3857");
        if (rand() > 0.72) box(c, i + 1, row + 1, w * 0.42, 1, steel);
        i += w;
      }
    }
    for (let j = 0; j < 3; j++) {
      box(c, x - r, y - 4 + 3 * j, 2 * r, 3, ["#4c7886", steel, navy][j]);
      for (let i = 0; i < r * 0.33; i++) {
        box(c, x - r + rand() * r * 1.9, y - 4 + 3 * j, 4 + rand() * 5, 1, j === 0 ? "#8fb39e" : "#192f53");
      }
    }
    box(c, x - r, y + 4, 2 * r, 2, deep);
    for (let x1 = x - r; x1 < x + r; x1 += 17) box(c, x1, y - 4, 1, 6, deep);
    for (let i = 0; i < r; i++) {
      const k = x + (rand() - 0.5) * (r * 2 - 6);
      const y1 = y - 7 - rand() * 4;
      line(c, k, y - 4, k + (rand() - 0.5) * 7, y1, rand() > 0.4 ? "#215a60" : "#1f4757");
    }
  }

  // Every coin has a separate edge and face. Orthographic projection gives
  // it thickness and reverses the highlight as the face turns away.
  function coin(c, x, y, r, angle) {
    const nx = cos(angle),
      width = Math.max(1, round(abs(nx) * r));
    const rim = Math.max(1, round(r * 0.24)),
      d = sin(angle) > 0 ? 1 : -1;
    oval(c, x + d * rim, y, width, r, "#9c4019");
    for (let i = -r + 2; i < r; i += 3) box(c, x + d * (width + rim - 1), y + i, 1, 1, "#ffbc46");
    oval(c, x, y, width, r, gold);
    if (width > 2) {
      oval(c, x, y, width - 1, r - 1, orange);
      oval(c, x, y, width - 2, r - 2, "#ffc337");
      const z = round(width * 0.4);
      line(c, x - z, y - r * 0.74, x + z, y - r * 0.74, cream);
      if (width > r * 0.61 && r >= 6) {
        // A tiny dollar sign on the coin face, visible only at a readable angle.
        const unit = r >= 9 ? 2 : 1;
        for (const [row, bits] of [4, 15, 20, 14, 5, 30, 4].entries())
          for (let k = 0; k < 5; k++)
            if (bits & (16 >> k)) box(c, x + (k - 2) * unit, y + (row - 3) * unit, unit, unit, rust);
      }
    } else box(c, x, y - r + 1, 1, r * 1.32, sun);
    if (nx > 0.87) box(c, x - width + 2, y - r / 2, 1, 3, cream);
  }
  function stack(c, x, y, n) {
    for (let i = 0; i < n; i++) {
      const r = y - i * 3;
      box(c, x - 6, r, 13, 3, "#9d401a");
      box(c, x - 5, r, 10, 2, orange);
      box(c, x - 4, r, 3, 2, gold);
      box(c, x + 2, r, 1, 2, rust);
      box(c, x - 5, r - 1, 11, 1, sun);
    }
  }
  function stash(c, x, y, t, open = 0, lights = 0) {
    const rng = random(53);
    c.save();
    c.translate(round(x), round(y));
    glow(c, 0, -34, 78, "#ffad20", 0.27 + 0.1 * sin(t * 2) + open * 0.29);
    // Lid, brass trim, rivets and a bright line along the join.
    const lift = round(open * 13);
    c.save();
    c.translate(0, -lift);
    stone(c, -43, -53, 86, 24, 5, deep);
    stone(c, -41, -52, 82, 23, 4, "#813c29");
    stone(c, -39, -50, 78, 21, 3, "#e07a34");
    for (let row = 0; row < 3; row++) {
      box(c, -39, -48 + row * 7, 78, 6, ["#ca5928", "#a23e22", "#78312a"][row]);
      box(c, -39, -48 + row * 7, 77, 1, row ? orange : "#ffbf51");
      for (let i = 0; i < 7; i++) box(c, -37 + 70 * rng(), -46 + row * 7 + rng() * 2, 3 + rng() * 5, 1, "#883524");
    }
    for (const dx of [-38, -25, 18, 31]) {
      box(c, dx, -50, 7, 20, rust);
      box(c, dx, -51, 6, 20, gold);
      box(c, dx, -50, 1, 19, cream);
      box(c, dx, -41, 6, 2, sun);
      for (const j of [-46, -36]) {
        box(c, dx + 2, j, 2, 2, rust);
        box(c, dx + 2, j, 1, 1, cream);
      }
    }
    box(c, -42, -32, 84, 4, rust);
    box(c, -41, -32, 82, 2, sun);
    c.restore();
    if (lift) {
      box(c, -40, -29 - lift, 80, lift, deep);
      glow(c, 0, -29 - lift / 2, 42, gold, 0.85);
    }
    for (let j = 0; j < 23; j++) {
      const k = -36 + 72 * rng();
      coin(c, round(k), -29 - round((4 + lift * 0.39) * rng()), 3, rng() * 3);
    }
    stone(c, -44, -28, 88, 30, 2, deep);
    box(c, -42, -27, 84, 27, "#733129");
    box(c, -40, -26, 80, 23, "#ad4a24");
    for (let i = 0; i < 3; i++) {
      box(c, -41, -25 + i * 7, 82, 1, "#df6824");
      box(c, -41, -20 + i * 7, 82, 2, "#742a25");
    }
    box(c, -42, -27, 84, 3, gold);
    box(c, -42, -27, 84, 1, cream);
    box(c, -42, -5, 84, 3, orange);
    box(c, -42, -5, 84, 1, gold);
    for (const dx of [-41, -25, 18, 34]) {
      box(c, dx, -26, 7, 25, rust);
      box(c, dx, -26, 6, 24, gold);
      box(c, dx, -21, 6, 10, "#db661f");
      box(c, dx, -24, 1, 20, sun);
      for (const j of [-23, -8]) {
        box(c, dx + 2, j, 2, 2, rust);
        box(c, dx + 2, j, 1, 1, cream);
      }
    }
    // One lock, with five house lights.
    stone(c, -11, -36, 22, 23, 4, deep);
    stone(c, -10, -35, 20, 21, 3, orange);
    stone(c, -9, -34, 18, 19, 3, sun);
    stone(c, -7, -32, 14, 16, 2, gold);
    oval(c, 0, -27, 3, 3, deep);
    box(c, -1, -26, 3, 7, deep);
    for (let j = 0; j < 5; j++) {
      box(c, -14 + 6 * j, -10, 5, 4, deep);
      box(c, -13 + 6 * j, -9, 3, 2, j < lights ? ice : steel);
    }
    glow(c, 0, -30, 26, "#ff9514", 0.35 + 0.15 * sin(t * 3));
    for (const [dx, n] of [
      [-47, 3],
      [-38, 2],
      [52, 5],
      [39, 3],
      [30, 2],
    ])
      stack(c, dx, 0, n);
    star(c, 31, -53 - lift, t * 3, cream);
    star(c, -44, -10, t * 3 + 2, cream);
    c.restore();
  }

  // Each robot has an articulated neck and arms. Tool and head positions
  // are quantized independently so the lens can follow the gold trail.
  const sprite = layer(88, 78);
  function investigator(dest, x, y, t, id, facing = 1, scale = 1, accent = colors[id], stride = 0) {
    const c = sprite;
    c.clearRect(0, 0, 88, 78);
    const coat = [gold, "#82b1c9", "#ef7642", mint, "#ae9ae2", "#a9d568", red, "#5ca1dd"][id];
    const fold = ["#9c4e29", "#31557b", "#873228", "#187277", "#73558e", "#427552", "#b12845", "#294484"][id];
    const metal = id % 2 ? "#415c83" : "#395880";
    const breath = round(sin(t * 2.5 + id) * 1.3),
      step = round(2 * sin(t * 1.72 + id)),
      blink = (t + id * 0.47) % 3.73 < 0.16;
    const glance = round(2 * look + sin(t * 1.5 + id));
    c.save();
    c.translate(40, 72);
    oval(c, 0, 0, 20, 3, "#040a1c");
    for (const sign of [-1, 1]) {
      c.save();
      c.translate(round(sign * stride * 3), -round(Math.max(0, sign * stride) * 3));
      box(c, sign * 8 - 4, -11, 8, 9, metal);
      box(c, sign * 8 - 4, -6, 8, 3, navy);
      stone(c, sign * 8 - 5, -5, 13, 6, 1, deep);
      box(c, sign * 8 - 3, -4, 9, 2, steel);
      box(c, sign * 8 + 3, -4, 3, 1, gray);
      c.restore();
    }
    // Satchel, brass buttons and a high collar.
    stone(c, -20, -29, 14, 20, 2, deep);
    box(c, -19, -26, 8, 14, fold);
    box(c, -18, -24, 7, 2, coat);
    box(c, -17, -22, 2, 3, gold);
    stone(c, -14, -30, 29, 24, 3, deep);
    stone(c, -12, -28, 25, 21, 2, fold);
    box(c, -8, -26, 17, 19, coat);
    box(c, -1, -24, 6, 18, fold);
    box(c, 4, -23, 4, 16, coat);
    for (let i = 0; i < 2; i++) box(c, 1, -17 + i * 6, 2, 2, cream);
    line(c, -11, -27, 0, -16, deep, 2);
    line(c, 11, -27, 3, -16, deep, 2);
    line(c, -12, -21, 12, -12, navy, 2);
    box(c, -7, -21, 5, 4, orange);
    box(c, -6, -20, 3, 2, sun);
    // Shoulders and the hand carrying each tool.
    const hand = -20 + step + breath + round(2 * stride);
    line(c, -14, -25, -18, -15, deep, 6);
    line(c, -14, -25, -18, -17, coat, 4);
    stone(c, -19, -15, 8, 7, 2, deep);
    box(c, -17, -14, 5, 3, gray);
    line(c, 10, -25, 17, hand, deep, 7);
    line(c, 11, -24, 18, hand, coat, 4);
    box(c, 17, hand, 7, 7, deep);
    box(c, 18, hand, 5, 4, steel);
    box(c, -14, -28, 29, 5, fold);
    box(c, -14, -28, 29, 2, coat);
    line(c, -10, -27, -22, -26 + step, coat, 3);
    line(c, -21, -26 + step, -29, -31 + step, fold, 3);
    c.save();
    c.translate(0, breath);
    // The same luminous eyes and detachable earpieces as the harbor agent.
    stone(c, -19, -51, 39, 26, 4, deep);
    stone(c, -17, -49, 35, 23, 3, metal);
    stone(c, -14, -47, 32, 19, 3, gray);
    stone(c, -13, -46, 30, 17, 3, deep);
    box(c, -9, -45, 22, 1, steel);
    for (const side of [-1, 1]) {
      const u = side * 18 - 2;
      stone(c, u, -43, 6, 12, 1, deep);
      box(c, u + 1, -42, 4, 9, fold);
      box(c, u + 2, -41, 2, 6, coat);
      const eye = side * 7 + glance;
      if (blink) box(c, eye, -36, 6, 2, accent);
      else {
        box(c, eye, -41, 5, 8, accent);
        box(c, eye + 1, -40, 2, 5, cream);
        glow(c, eye + 2, -37, 7, accent, 0.26);
      }
    }
    if (id === 0) {
      // A trilby with a raised crown, pinched brim, ribbon and a copper pin.
      stone(c, -23, -54, 46, 7, 2, deep);
      box(c, -21, -53, 42, 4, "#ca7434");
      box(c, -21, -53, 42, 1, sun);
      stone(c, -15, -65, 29, 15, 3, deep);
      stone(c, -13, -64, 26, 13, 2, "#d3873c");
      box(c, -10, -64, 19, 2, "#fdd779");
      box(c, 6, -61, 6, 7, gold);
      box(c, -14, -57, 28, 4, rust);
      box(c, -13, -57, 26, 1, "#572837");
      box(c, -12, -56, 4, 3, sun);
      box(c, -11, -55, 2, 1, orange);
      box(c, -23, -49, 45, 1, "#84442a");
      box(c, 12, -51, 8, 1, cream);
    } else if (id === 3) {
      // Checked cap, ear flaps and double peak.
      oval(c, -1, -50, 17, 12, deep);
      oval(c, -1, -51, 15, 10, fold);
      for (let j = 0; j < 3; j++)
        for (let i = -3; i <= 3; i++) {
          if (abs(i) + j > 4) continue;
          if ((i + j) % 2) box(c, i * 4 - 3, -53 - 3 * j, 4, 3, coat);
        }
      box(c, -21, -52, 44, 5, deep);
      box(c, -20, -51, 42, 3, fold);
      box(c, 7, -51, 14, 2, coat);
      box(c, -4, -64, 6, 3, deep);
      box(c, -3, -64, 4, 2, coat);
    } else if (id === 2 || id === 4) {
      stone(c, -17, -58, 33, 11, 3, deep);
      stone(c, -15, -57, 29, 9, 2, fold);
      box(c, -13, -55, 24, 2, coat);
      stone(c, -20, -51, 39, 5, 1, deep);
      box(c, -19, -50, 37, 2, coat);
      oval(c, -1, -60, 4, 3, coat);
    } else {
      box(c, -2, -62, 3, 13, steel);
      box(c, -2, -62, 1, 11, cream);
      oval(c, -1, -62, 4, 4, deep);
      oval(c, -1, -62, 3, 3, coat);
      glow(c, -1, -62, 12, coat, 0.56 + 0.3 * sin(t * 4));
    }
    c.restore();
    if (id === 0) {
      const lx = 26 + step,
        ly = -34 + round(2 * sin(t * 2.2));
      line(c, 19, hand + 2, lx - 6, ly + 6, deep, 5);
      line(c, 20, hand + 2, lx - 6, ly + 6, gold, 2);
      oval(c, lx, ly, 12, 12, deep);
      oval(c, lx, ly, 10, 10, gold);
      oval(c, lx, ly, 9, 9, sun);
      oval(c, lx, ly, 8, 8, shade);
      oval(c, lx, ly, 7, 7, "#26758e");
      oval(c, lx + 1, ly - 1, 5, 5, "#47adba");
      line(c, lx - 5, ly, lx, ly - 5, ice, 2);
      box(c, lx - 2, ly + 4, 5, 1, ice);
      star(c, lx + 8, ly - 5, t * 2.25, cream);
    } else if (id === 3) {
      // An illuminated folded chart.
      const yy = hand - 6;
      for (let i = 0; i < 3; i++) {
        const u = 7 + 7 * i,
          py = yy + (i === 1 ? 2 : 0);
        box(c, u, py, 8, 16, deep);
        box(c, u + 1, py + 1, 7, 14, i === 1 ? "#dc964d" : "#ffdc83");
        box(c, u + 1, py + 2, 6, 1, cream);
      }
      line(c, 10, yy + 10, 14, yy + 7, rust);
      line(c, 15, yy + 7, 20, yy + 10, rust);
      line(c, 21, yy + 4, 25, yy + 8, red);
      line(c, 25, yy + 4, 21, yy + 8, red);
    } else {
      const yy = hand;
      box(c, 14, yy - 7, 13, 10, navy);
      box(c, 15, yy - 6, 11, 8, accent);
      line(c, 15, yy - 5, 20, yy - 1, navy);
      line(c, 25, yy - 5, 20, yy - 1, navy);
    }
    c.restore();
    // Composite at whole-pixel boundaries. Never blur the single-cell eyes or buttons.
    dest.save();
    dest.imageSmoothingEnabled = false;
    dest.translate(round(x), round(y));
    dest.scale(facing, 1);
    dest.drawImage(c.canvas, -round(40 * scale), -round(72 * scale), round(88 * scale), round(78 * scale));
    dest.restore();
  }

  function pier(v) {
    const { w, h, middle: x, base: y, small } = v,
      c = layer(w, h);
    const range = small ? 65 : 95;
    for (const s of [-1, 1]) {
      const edge = round(x + s * range),
        post = round(x + s * (range - 34));
      cable(c, post, y + 6, edge, y - 5, 12, deep);
      cable(c, post, y + 11, edge, y, 13, navy);
      for (let j = 0; j <= 7; j++) {
        const f = j / 7;
        box(c, post + (edge - post) * f, y + 7 - 11 * f + 12 * 4 * f * (1 - f), 1, 6, steel);
      }
      const side = s === 1 ? w : 0;
      for (let j = 0; j < 2; j++) {
        const yy = y - 73 - 13 * j;
        cable(c, side, yy, edge, y - 41, 15 + 12 * j, deep);
      }
      outcrop(c, (edge + side) / 2 + 5 * s, y - 3, round(abs(edge - side) / 2) + 8, h);
    }
    outcrop(c, x, y + 6, small ? 48 : 63, h);
    return c.canvas;
  }

  // The detective crews' messages travel on two arcs, one in each direction.
  function relay(c, v, t) {
    const { middle: x, base: y, small } = v;
    for (const s of [-1, 1]) {
      const span = Math.min(small ? 94 : 145, v.w * 0.325);
      const X = (f) => x + s * (span * (1 - f) + 20 * f);
      const Y = (f) => y - 28 - 16 * f - (small ? 18 : 39) * f * (1 - f) * 4;
      for (let j = 0; j < 37; j += 2) box(c, X(j / 37), Y(j / 37), 1, 1, s > 0 ? gold : ice);
      const f = (t * 0.25 + (s > 0 ? 0.42 : 0)) % 1;
      const px = X(f),
        py = Y(f);
      glow(c, px, py, 8, s > 0 ? gold : ice, 0.6);
      box(c, px - 4, py - 3, 9, 7, deep);
      box(c, px - 3, py - 2, 7, 5, s > 0 ? gold : ice);
      line(c, px - 3, py - 2, px, py, navy);
      line(c, px + 3, py - 2, px, py, navy);
    }
  }
  function crew(c, v, t) {
    const { w, h, middle: x, base: y, small } = v;
    relay(c, v, t);
    const gap = small ? 89 : Math.min(w * 0.295, 165);
    if (!small) {
      // The rear pair on a separate step each side of the team leaders.
      investigator(c, x - gap - 47, y - 9, t + 1.4, 1, 1, 0.73);
      investigator(c, x + gap + 50, y - 9, t + 0.25, 2, -1, 0.77);
    }
    investigator(c, x - gap, y - 6, t, 0, 1, small ? 0.85 : 1.16);
    investigator(c, x + gap, y - 7, t + 0.74, 3, -1, small ? 0.88 : 1.12);
    if (!small) investigator(c, x + gap - 28, y - 1, t + 3.1, 4, -1, 0.54);
    else {
      investigator(c, x - 123, y - 4, t + 0.65, 1, 1, 0.49);
      investigator(c, x + 122, y - 3, t + 0.75, 2, -1, 0.51);
      investigator(c, x + 68, y + 2, t + 1.1, 4, -1, 0.42);
    }
    const beat = t % 8,
      lights = Math.min(5, 1 + Math.floor(beat));
    const cycle = ease((beat - 4) / 0.58) * ease((7.6 - beat) / 0.68);
    const lift = (1 - cos(cycle * Math.PI)) * 0.5;
    for (let i = -2; i <= 2; i++) {
      const angle = t * 2.25 + i * 0.84,
        alt = abs(i) * 7;
      const px = x + i * (small ? 21 : 25) + round(2 * sin(angle * 0.8));
      const py = round(y - (small ? 78 : 85) + alt + 3 * sin(angle) - cycle * 12);
      glow(c, px, py, 14, gold, 0.29);
      coin(c, px, py, i === 0 ? 11 : 8, angle);
      star(c, px + 7, py - 6, angle * 1.7, cream);
    }
    stash(c, x, y + 2, t, lift, lights);
    for (let i = 0; i < 22; i++) {
      const k = (t * 0.32 + i * 0.34) % 1;
      const px = x + sin(i * 3.71) * (18 + 33 * k),
        py = y - 34 - 65 * k;
      if (i % 3 === 0) star(c, px, py, t * 2.1 + i * 2.3, sun);
      else if (k < 0.9) box(c, px, py, 1, 1, k < 0.58 ? sun : gold);
    }
    // A small lookout over the skyline. A pair of red eyes crosses between rooftops.
    const pass = (t % 18) / 18;
    const dx = round(w * (0.36 + 0.28 * pass)),
      dy = round(y - 46 - 13 * sin(pass * Math.PI));
    if (abs(dx - x) > 56 && w > 400) {
      box(c, dx, dy, 10, 6, deep);
      box(c, dx + 1, dy + 1, 3, 2, red);
      box(c, dx + 6, dy + 1, 3, 2, red);
    }
    for (let i = 0; i < 19; i++) {
      const X = (i * 79 + 9) % w,
        Y = (i * 47 + 3) % (h - 100);
      if (Y > 12 && Y < v.clear && abs(X - x) < (small ? 0.49 : 0.37) * w) continue;
      star(c, X, Y, t * 1.7 + i, ice);
    }
  }

  function channel(c, v, t) {
    const { sea, w, h, middle: x, small } = v;
    const n = small ? 62 : 116;
    c.save();
    c.globalCompositeOperation = "lighter";
    c.lineWidth = 0.29;
    c.strokeStyle = "#45c5cd57";
    const tracks = new Path2D(),
      glints = new Path2D();
    for (let j = 0; j < 21; j++) {
      const u = j / 20,
        z = u * u;
      for (let i = 0; i <= n; i++) {
        const px = x + (i / n - 0.5) * w * (0.63 + z);
        const swell = sin(px * 0.079 + t * 1.6 + u * 9) + 0.66 * cos(px * 0.15 - u * 13 + t * 0.92);
        const y = sea + 2 + (h - sea) * z + swell * (0.36 + z * 2);
        if (i === 0) tracks.moveTo(px, y);
        else tracks.lineTo(px, y);
        if (swell > 0.2) glints.rect(px, y, 0.48 + z, 0.29 + 0.45 * z);
      }
    }
    c.stroke(tracks);
    c.fillStyle = "#75edf497";
    c.fill(glints);
    c.restore();
  }
  function paint() {
    if (!world) return;
    const ctx = surface,
      w = world.w,
      h = world.h;
    ctx.setTransform(screen.width / w, 0, 0, screen.height / h, 0, 0);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(sky, 0, 0);
    channel(ctx, world, seconds);
    actors.clearRect(0, 0, w, h);
    actors.drawImage(shore, 0, 0);
    crew(actors, world, seconds);
    ctx.drawImage(actors.canvas, 0, 0);
  }
  function resize() {
    const width = stage.clientWidth,
      height = stage.clientHeight;
    if (width === 0 || height === 0) return;
    const maxDensity = Math.min(2, 1900 / width, window.devicePixelRatio || 1);
    screen.width = round(width * maxDensity);
    screen.height = round(height * maxDensity);
    const clearHeight =
      stage.querySelector(".case-actions").getBoundingClientRect().bottom - stage.getBoundingClientRect().top;
    const small = width < 770;
    const pixel = Math.max(
      width / 920,
      Math.min((height - clearHeight) / (small ? 125 : 137), width / (small ? 276 : 428), 4.8),
    );
    const w = round(width / pixel),
      h = round(height / pixel);
    world = { w, h, middle: round(w / 2), base: h - 24, sea: h - 66, clear: round(clearHeight / pixel) + 4, small };
    sky = town(world);
    shore = pier(world);
    actors = layer(w, h);
    paint();
  }
  function activate() {
    cancelAnimationFrame(raf);
    toggle.setAttribute("aria-label", running ? "Pause animation" : "Play animation");
    stage.dataset.moving = String(running);
    if (running && visible && !document.hidden) {
      previous = performance.now();
      raf = requestAnimationFrame(frame);
    }
  }
  function frame(now) {
    const delta = now - previous;
    if (delta >= 1000 / 31) {
      previous = now;
      seconds += Math.min(90, delta) / 1000;
      look += (target - look) * 0.14;
      paint();
    }
    raf = requestAnimationFrame(frame);
  }
  if (surface) {
    resize();
    new ResizeObserver(resize).observe(stage);
    new ResizeObserver(resize).observe(stage.querySelector(".headline"));
    new IntersectionObserver((entries) => {
      visible = entries[entries.length - 1].isIntersecting;
      activate();
    }).observe(stage);
    stage.addEventListener("pointermove", (e) => {
      const bounds = stage.getBoundingClientRect();
      target = (2 * (e.clientX - bounds.left)) / bounds.width - 1;
    });
    stage.addEventListener("pointerleave", () => {
      target = 0;
    });
    document.addEventListener("visibilitychange", activate);
    motion.addEventListener("change", () => {
      running = !motion.matches;
      activate();
    });
    toggle.hidden = false;
    toggle.addEventListener("click", () => {
      running = !running;
      activate();
    });
    activate();
  }

  // This is a model of the last lock, with all other requirements assumed.
  // Choosing a house only changes this local set, which resets on reload.
  const lockCtx = lock.getContext("2d");
  document.querySelector(".lock-action").hidden = false;
  document.querySelector(".demo-instruction").hidden = false;
  function drawLock(lift) {
    if (!lockCtx) return;
    const c = lockCtx;
    c.clearRect(0, 0, 360, 88);
    const team = Array.from(pressed);
    for (let i = 0; i < 5; i++) {
      const x = 34 + 48 * i;
      if (i < team.length) {
        const house = team[i];
        box(c, x, 43, 47, 1, colors[house]);
        glow(c, x, 40, 29, colors[house], 0.22);
        investigator(c, x, 69, 1.26 + house, house, 1, 0.68);
      } else {
        for (let j = 0; j < 34; j += 4) {
          box(c, x - 17 + j, 30, 2, 1, steel);
          box(c, x - 17 + j, 63, 2, 1, steel);
        }
        for (let j = 0; j < 34; j += 4) {
          box(c, x - 17, 30 + j, 1, 2, steel);
          box(c, x + 16, 30 + j, 1, 2, steel);
        }
        box(c, x - 5, 45, 11, 2, gray);
        box(c, x, 41, 2, 11, gray);
      }
    }
    c.save();
    c.translate(304, 72);
    c.scale(0.83, 0.83);
    stash(c, 0, 0, 0, lift, pressed.size);
    c.restore();
    if (lift > 0)
      for (let j = 0; j < 3; j++) coin(c, 282 + j * 22, 27 - 16 * lift + abs(j - 1) * 6, 5, lift * 3 + j * 0.42);
  }
  let opening = 0;
  function updateTeam() {
    const complete = pressed.size === 5;
    for (const [index, button] of [...houses.children].entries()) {
      const active = pressed.has(index);
      button.setAttribute("aria-pressed", String(active));
      button.disabled = complete && !active;
    }
    counter.textContent = complete
      ? "5 of 5 houses. Practice lock open!"
      : pressed.size + " of 5 houses. Choose " + (5 - pressed.size) + " more.";
    reset.disabled = !pressed.size;
    cancelAnimationFrame(opening);
    if (complete && running) {
      const start = performance.now();
      const unlock = (now) => {
        const f = ease((now - start) / 520);
        drawLock(0.5 - 0.5 * cos(Math.PI * f));
        if (f < 1) opening = requestAnimationFrame(unlock);
      };
      opening = requestAnimationFrame(unlock);
    } else drawLock(complete ? 1 : 0);
  }
  motion.addEventListener("change", () => {
    if (motion.matches) {
      cancelAnimationFrame(opening);
      drawLock(pressed.size === 5 ? 1 : 0);
    }
  });
  names.forEach((name, index) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "house";
    button.textContent = name;
    button.addEventListener("click", () => {
      if (pressed.has(index)) pressed.delete(index);
      else if (pressed.size < 5) pressed.add(index);
      updateTeam();
    });
    houses.append(button);
  });
  reset.addEventListener("click", () => {
    pressed.clear();
    updateTeam();
    houses.firstElementChild.focus({ preventScroll: true });
  });
  lock.hidden = !lockCtx;
  houses.hidden = false;
  reset.hidden = false;
  updateTeam();

  // A short, one-shot illustration of the three-agent gate. Nothing is
  // scheduled when the scene leaves the viewport. Replay is user driven.
  const bridge = document.querySelector(".crossing");
  const theater = bridge.querySelector("canvas").getContext("2d");
  const replay = bridge.querySelector(".replay");
  if (theater) {
    const c = theater,
      duration = 4.8,
      mid = 296;
    const backdrop = town({ w: 384, h: 108, sea: 78, clear: 0, small: true });
    const floor = layer(384, 108);
    floor.drawImage(backdrop, 0, 0);
    box(floor, 0, 0, 384, 108, "#03153258");
    for (const x of [0, 96, 192, 288, 384]) {
      for (let j = 0; j < 2; j++) cable(floor, x - 96, 62 + j * 4, x, 62 + j * 4, 14, shade);
      box(floor, x - 2, 56, 5, 43, deep);
      box(floor, x - 2, 56, 5, 2, gold);
      glow(floor, x, 56, 9, gold, 0.6);
    }
    box(floor, 0, 92, 384, 16, deep);
    for (let i = 0; i < 384; i += 16) {
      box(floor, i, 92, 15, 2, gray);
      box(floor, i, 94, 15, 4, steel);
      line(floor, i, 99, i + 11, 108, navy, 2);
      line(floor, i + 12, 99, i + 1, 108, navy);
    }
    for (let s of [-1, 1]) {
      const dx = mid + 34 * s;
      stone(floor, dx - 9, 20, 18, 72, 3, deep);
      box(floor, dx - 7, 22, 14, 68, navy);
      box(floor, dx - 7, 22, 2, 66, steel);
      box(floor, dx + 5, 22, 2, 66, steel);
      for (let j = 0; j < 7; j++) {
        box(floor, dx - 7, 23 + j * 9, 14, 2, deep);
        box(floor, dx - 5, 25 + j * 9, 10, 1, steel);
      }
    }
    stone(floor, mid - 46, 8, 92, 20, 4, deep);
    stone(floor, mid - 43, 10, 86, 16, 3, steel);
    stone(floor, mid - 40, 11, 80, 14, 2, navy);
    for (let j = 0; j < 4; j++) {
      const xx = mid - 31 + j * 20;
      box(floor, xx, 5, 6, 3, deep);
    }
    let time = motion.matches ? duration : 0,
      cue = 0,
      then = 0,
      onScreen = false;
    const curve = (q) => ease(q) ** 2 * (3 - 2 * ease(q));
    function show(t) {
      c.drawImage(floor.canvas, 0, 0);
      const open = curve((t - 3) / 0.77);
      const arrived = [0, 1.45, 2.85];
      for (let i = 0; i < 3; i++) {
        const lamp = t >= arrived[i],
          xx = mid - 18 + i * 18;
        box(c, xx - 5, 13, 10, 10, deep);
        box(c, xx - 4, 14, 8, 8, lamp ? mint : "#355470");
        if (lamp) {
          box(c, xx - 3, 15, 4, 2, cream);
          glow(c, xx, 18, 13, mint, 0.5);
        }
      }
      const ht = round(60 * (1 - open));
      if (ht > 0) {
        for (let i = -3; i <= 3; i++) {
          box(c, mid + i * 7 - 2, 27, 5, ht, deep);
          box(c, mid + i * 7 - 1, 27, 2, ht, steel);
        }
        box(c, mid - 25, ht + 25, 50, 5, deep);
        box(c, mid - 24, ht + 26, 48, 1, gold);
      } else {
        glow(c, mid, 61, 38, mint, 0.2);
        for (let j = 0; j < 3; j++) {
          const k = mid - 20 + j * 12 + round((t - 3.7) * 15);
          line(c, k, 55, k + 6, 61, ice, 2);
          line(c, k + 6, 61, k, 67, ice, 2);
        }
      }
      // A footfall bobs on each quarter-cycle and settles as the team stops.
      for (const [i, agent] of [0, 3, 2].entries()) {
        const q = i === 0 ? 1 : curve((t - (i - 1) * 1.38 - 0.2) / 1.25);
        const dash = curve((t - 3.54) / 1.24);
        const x = -38 + (249 - i * 53) * q + dash * (130 - i * 2);
        const walking = (q > 0 && q < 1) || (dash > 0 && dash < 1);
        const bounce = walking ? round(3 * abs(sin(t * 16 + i))) : 0;
        if (x > -34)
          investigator(c, x, 90 - bounce, t + i * 0.61, agent, 1, 0.88, colors[agent], walking ? sin(t * 16 + i) : 0);
      }
      star(c, mid - 43, 11, 3 * t, ice);
    }
    const advance = (now) => {
      time = Math.min(duration, time + Math.min(0.1, (now - then) / 1000));
      then = now;
      show(time);
      if (time < duration) cue = requestAnimationFrame(advance);
    };
    function refresh() {
      cancelAnimationFrame(cue);
      show(running ? time : duration);
      if (running && onScreen && !document.hidden && time < duration) {
        then = performance.now();
        cue = requestAnimationFrame(advance);
      }
    }
    bridge.hidden = false;
    replay.hidden = !running;
    replay.addEventListener("click", () => {
      time = 0;
      refresh();
    });
    function followMotion() {
      replay.hidden = !running;
      if (running) time = 0;
      refresh();
    }
    toggle.addEventListener("click", followMotion);
    motion.addEventListener("change", followMotion);
    document.addEventListener("visibilitychange", refresh);
    new IntersectionObserver(
      (entries) => {
        onScreen = entries[entries.length - 1].intersectionRatio >= 0.35;
        refresh();
      },
      { threshold: 0.35 },
    ).observe(bridge);
    refresh();
  }

  const copy = document.querySelector(".copy");
  const sentence = document.querySelector(".sentence");
  let tip;
  copy.hidden = false;
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(sentence.textContent.trim());
      copy.textContent = "Copied";
    } catch {
      const range = document.createRange();
      range.selectNodeContents(sentence);
      window.getSelection().removeAllRanges();
      window.getSelection().addRange(range);
      copy.textContent = "Selected";
    }
    clearTimeout(tip);
    tip = setTimeout(() => {
      copy.textContent = "Copy";
    }, 2200);
  });
  function jump() {
    const item = document.getElementById(location.hash.slice(1));
    if (item?.tagName === "DETAILS") item.open = true;
  }
  window.addEventListener("hashchange", jump);
  jump();
})();
