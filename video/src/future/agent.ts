import * as T from "three";
import { disc, enamel, glass, ink, place, print, ring, rounded, solid, tau } from "./studio";

export function agent(color: number, name: string, side: number) {
  const group = new T.Group();
  const milk = enamel(0xe7e8df, 0.36, 0.18);
  const steel = enamel(0x7b8287, 0.98, 0.19);
  const black = enamel(ink, 0.78, 0.24);
  const tint = glass(color);
  const accent = enamel(color, 0.38, 0.2);
  const light = solid(color);
  // The cassette has a glazed back, a machined seam and a dark curved visor.
  rounded(group, 2.44, 1.78, 1.38, 0.46, tint, 0, 0, -0.23);
  rounded(group, 2.43, 1.77, 1.26, 0.44, steel, 0, 0, -0.07);
  rounded(group, 2.49, 1.83, 1.23, 0.45, milk, 0, 0, 0.04);
  rounded(group, 2.31, 1.64, 0.71, 0.35, black, 0, 0.015, 0.365);
  rounded(group, 2.25, 1.57, 0.67, 0.33, steel, 0, 0.015, 0.42);
  rounded(group, 2.19, 1.51, 0.64, 0.32, enamel(0x080e15, 0.18, 0.19), 0, 0.015, 0.466);

  const eyes = new T.Group();
  eyes.position.set(0.035 * side, 0.015, 0.8);
  group.add(eyes);
  for (const x of [-0.382, 0.382]) {
    rounded(eyes, 0.198, 0.485, 0.053, 0.026, light, x, 0.025, 0);
    for (let j = 0; j < 6; j++)
      rounded(eyes, 0.205, 0.009, 0.006, 0.002, black, x, -0.17 + j * 0.079, 0.029);
  }
  const brow = rounded(group, 0.47, 0.048, 0.03, 0.015, accent, 0, 0.77, 0.612);
  brow.rotation.x = -0.35;
  print(group, name, "#ffffff", 0.73, 0, -0.48, 0.792);
  const port = new T.Group();
  group.add(port);
  port.rotation.y = (-Math.PI / 2) * side;
  port.position.x = -1.205 * side;
  disc(port, 0.529, 0.118, black);
  ring(port, 0.466, 0.052, steel, 0, 0, 0.072);
  disc(port, 0.423, 0.058, accent, 0, 0, 0.09);
  disc(port, 0.358, 0.063, black, 0, 0, 0.119);
  disc(port, 0.319, 0.085, tint, 0, 0, 0.161);
  for (let i = 0; i < 32; i++) {
    const a = (tau * i) / 32;
    const dash = rounded(
      port,
      0.012,
      0.064,
      0.019,
      0.004,
      i % 4 === 0 ? milk : steel,
      0.27 * Math.sin(a),
      0.27 * Math.cos(a),
      0.205,
    );
    dash.rotation.z = -a;
  }
  ring(port, 0.158, 0.028, light, 0, 0, 0.217);
  disc(port, 0.119, 0.014, steel, 0, 0, 0.214);
  const antenna = new T.Group();
  group.add(antenna);
  antenna.position.set(-0.66 * side, 0.73, -0.18);
  antenna.rotation.z = 0.18 * side;
  rounded(antenna, 0.17, 0.27, 0.17, 0.06, steel);
  place(antenna, new T.CylinderGeometry(0.031, 0.048, 0.33, 24), black, 0, 0.24, 0);
  place(antenna, new T.SphereGeometry(0.118, 40, 24), accent, 0, 0.45, 0);
  ring(antenna, 0.111, 0.014, milk, 0, 0.45, 0).rotation.x = Math.PI / 2;
  const jack = new T.Group();
  group.add(jack);
  jack.position.x = side * 1.21;
  jack.rotation.y = (side * Math.PI) / 2;
  disc(jack, 0.24, 0.1, black);
  ring(jack, 0.18, 0.041, accent, 0, 0, 0.064);
  disc(jack, 0.14, 0.1, light, 0, 0, 0.062);
  return { group, eyes, jack };
}

export function answerChip() {
  const g = new T.Group();
  rounded(g, 2.08, 1.02, 0.33, 0.165, glass(0x85efd7));
  rounded(g, 1.96, 0.91, 0.3, 0.15, enamel(0x101a1f, 0.6, 0.18), 0, 0, 0.06);
  print(g, "Walk away", "#f5fff9", 1.76, 0, 0.01, 0.22);
  return g;
}
