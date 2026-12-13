import * as T from "three";
import { disc, enamel, glass, gold, ink, mint, place, ring, solid, tau } from "./studio";

export function roadWheel() {
  const g = new T.Group();
  const metal = enamel(0x7d8586, 0.96, 0.18);
  const carbon = enamel(ink, 0.64, 0.26);
  const rubber = new T.MeshStandardMaterial({ color: 0x101417, roughness: 0.76 });
  const tyre = place(g, new T.TorusGeometry(1.96, 0.127, 48, 256), rubber);
  const rib = new T.BoxGeometry(0.014, 0.006, 0.18);
  const tread = new T.InstancedMesh(rib, rubber, 440);
  const temp = new T.Object3D();
  for (let i = 0; i < 440; i++) {
    const a = (tau * i) / 440;
    temp.position.set(-2.069 * Math.sin(a), 2.069 * Math.cos(a), 0);
    temp.rotation.set(0, 0.32 * (i % 2 === 0 ? 1 : -1), a, "ZYX");
    temp.updateMatrix();
    tread.setMatrixAt(i, temp.matrix);
  }
  tyre.add(tread);
  ring(g, 1.93, 0.015, enamel(0xa99072, 0.55, 0.44), 0, 0, 0.125);
  ring(g, 1.83, 0.07, carbon);
  ring(g, 1.871, 0.009, metal, 0, 0, 0.075);
  ring(g, 1.78, 0.021, glass(mint), 0, 0, 0.054);
  ring(g, 1.753, 0.005, solid(mint), 0, 0, 0.043);
  for (let i = 0; i < 24; i++) {
    const a = (tau * i) / 24;
    const spoke = new T.Group();
    g.add(spoke);
    spoke.rotation.z = a;
    place(spoke, new T.CylinderGeometry(0.006, 0.009, 1.67, 8), metal, 0, 0.963, 0).rotation.x =
      i % 2 ? 0.11 : -0.11;
    place(spoke, new T.CylinderGeometry(0.016, 0.012, 0.072, 10), carbon, 0, 1.735, 0);
    for (const edge of [-1, 1]) {
      const notch = place(
        spoke,
        new T.BoxGeometry(0.012, 0.06, 0.008),
        i % 6 === 0 ? solid(mint) : metal,
        0,
        1.823,
        edge * 0.071,
      );
      notch.rotation.z = 0.44;
    }
  }
  const aluminium = enamel(gold, 0.65, 0.22);
  disc(g, 0.19, 0.54, aluminium);
  for (const dir of [-1, 1]) {
    disc(g, 0.246, 0.032, carbon, 0, 0, dir * 0.207);
    ring(g, 0.214, 0.022, metal, 0, 0, dir * 0.222);
    disc(g, 0.128, 0.092, metal, 0, 0, dir * 0.264);
    disc(g, 0.09, 0.04, carbon, 0, 0, dir * 0.32);
    ring(g, 0.082, 0.01, solid(mint), 0, 0, dir * 0.343);
  }
  const arc = new T.TorusGeometry(1.84, 0.021, 8, 48, 0.38);
  place(g, arc, solid(mint), 0, 0, 0.073);
  place(g, arc, aluminium, 0, 0, 0.073).rotation.z = Math.PI;
  return g;
}
