import * as T from "three";
import { height, smooth, width } from "../timeline";
import { agent } from "./agent";
import { gold, mint, paint, place, solid, vec } from "./studio";

// A second focal plane of agents passing their own replies. The camera
// projects the whole exchange before the blur, so the parallax is real.
export function network(room: T.Scene) {
  const field = new T.Scene();
  field.background = room.background;
  field.environment = room.environment;
  field.environmentIntensity = 0.96;
  for (const item of room.children) if (item instanceof T.Light) field.add(item.clone());
  const copies = [
    [-6.8, -2.8, -3.3, 0.68],
    [-3.7, -3.2, -5.7, 0.49],
    [-0.1, -3.6, -4.4, 0.29],
    [2.3, 3.2, -5.4, 0.45],
    [5.1, 2.5, -3.1, 0.72],
    [7.8, 0.42, -5, 0.62],
    [-2.8, 4.7, -5.4, 0.51],
    [0.13, 2.34, -6.6, 0.27],
    [-5.6, 0.3, -6, 0.31],
    [4.3, 0.92, -7.2, 0.24],
  ];
  const models = [agent(gold, "", 1).group, agent(mint, "", -1).group];
  const nodes = copies.map(([x, y, z, r], i) => {
    const bot = models[i % 2].clone();
    bot.position.set(x, y, z);
    bot.scale.setScalar(r);
    bot.rotation.set(((i % 3) - 1) * 0.16, Math.sin(i + 2) * 0.7, Math.sin(i * 7.3) * 0.26);
    field.add(bot);
    return bot;
  });
  const messages = (
    [
      [0, 1],
      [1, 2],
      [2, 5],
      [5, 4],
      [4, 3],
      [3, 6],
      [6, 8],
      [0, 8],
      [4, 9],
      [7, 9],
      [3, 7],
    ] as const
  ).map(([i, j], k) => {
    const a = nodes[i].position,
      b = nodes[j].position;
    const path = new T.CubicBezierCurve3(
      a.clone(),
      a.clone().add(vec(2, Math.cos(k) * 2, -1)),
      b.clone().add(vec(-1, -2, 0.1)),
      b.clone(),
    );
    const hue = i % 2 ? mint : gold;
    for (let l = 0; l < 4; l++) {
      const offset = l * 0.045;
      const curve = new T.CubicBezierCurve3(
        a,
        path.v1.clone().add(vec(0, offset, 0)),
        path.v2.clone().add(vec(0.15, offset, 0)),
        b,
      );
      place(field, new T.TubeGeometry(curve, 60, l === 0 ? 0.011 : 0.004, 5), solid(hue));
    }
    const letter = place(field, new T.BoxGeometry(0.24, 0.16, 0.042), solid(hue));
    return { path, letter };
  });

  const background = paint(width, height, () => {});
  const backing = (background.image as HTMLCanvasElement).getContext("2d")!;
  room.background = background;
  return (renderer: T.WebGLRenderer, camera: T.Camera, age: number) => {
    if (age >= 150) {
      room.background = field.background;
      return;
    }
    room.background = background;
    messages.forEach(({ path, letter }, i) => {
      const p = (age / 80 + i * 0.377) % 1;
      letter.position.copy(path.getPoint(p));
      const dir = path.getTangent(p);
      letter.rotation.z = Math.atan2(dir.y, dir.x);
    });
    for (const [i, node] of nodes.entries()) {
      node.position.y = copies[i][1] + 0.12 * Math.sin(0.028 * age + i);
    }
    renderer.render(field, camera);
    backing.drawImage((field.background as T.Texture).image as HTMLCanvasElement, 0, 0);
    backing.save();
    backing.filter = "blur(10px)";
    backing.globalAlpha = 0.53 * (1 - smooth((age - 91) / 59));
    backing.drawImage(renderer.domElement, -8, -8, width + 16, height + 16);
    backing.restore();
    // Sunset and turquoise carry across the broken glass onto the studio wall.
    if (age < 99) {
      const light = 1 - smooth((age - 7) / 92);
      backing.save();
      backing.globalAlpha = 0.84 * light;
      const tint = backing.createLinearGradient(0, 0, width, height);
      tint.addColorStop(0, "#f44087");
      tint.addColorStop(0.33, "#ff934c");
      tint.addColorStop(0.62, "#ffc88722");
      tint.addColorStop(0.9, "#0de6e1");
      tint.addColorStop(1, "#528ce9");
      backing.fillStyle = tint;
      backing.fillRect(0, 0, width, height);
      backing.restore();
    }
    background.needsUpdate = true;
  };
}
