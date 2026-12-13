import * as T from "three";
import { RoundedBoxGeometry } from "three/examples/jsm/geometries/RoundedBoxGeometry.js";

export const tau = 2 * Math.PI;
export const vec = (x: number, y: number, z: number) => new T.Vector3(x, y, z);
export const ink = 0x10171d,
  mint = 0x00c7be,
  gold = 0xff9500;
export const enamel = (color: number, metalness = 0.22, roughness = 0.22) =>
  new T.MeshPhysicalMaterial({
    color,
    metalness,
    roughness,
    clearcoat: 1,
    clearcoatRoughness: 0.12,
  });
export function glass(color: number) {
  return new T.MeshPhysicalMaterial({
    color,
    roughness: 0.085,
    metalness: 0.035,
    ior: 1.47,
    transmission: 0.76,
    thickness: 0.41,
    attenuationColor: new T.Color(color),
    attenuationDistance: 0.8,
    clearcoat: 1,
    iridescence: 0.42,
    iridescenceIOR: 1.38,
    iridescenceThicknessRange: [210, 480],
  });
}
export const solid = (color: number) => new T.MeshBasicMaterial({ color });
export function place<M extends T.Material | T.Material[]>(
  parent: T.Object3D,
  geo: T.BufferGeometry,
  material: M,
  x = 0,
  y = 0,
  z = 0,
) {
  const mesh = new T.Mesh(geo, material);
  mesh.position.set(x, y, z);
  parent.add(mesh);
  return mesh;
}
export function rounded(
  g: T.Object3D,
  w: number,
  h: number,
  d: number,
  r: number,
  m: T.Material,
  x = 0,
  y = 0,
  z = 0,
) {
  return place(g, new RoundedBoxGeometry(w, h, d, 6, r), m, x, y, z);
}
export function ring(g: T.Object3D, r: number, tube: number, m: T.Material, x = 0, y = 0, z = 0) {
  return place(g, new T.TorusGeometry(r, tube, 18, 128), m, x, y, z);
}
export function disc(g: T.Object3D, r: number, thickness: number, m: T.Material, x = 0, y = 0, z = 0) {
  const mesh = place(g, new T.CylinderGeometry(r, r, thickness, 72), m, x, y, z);
  mesh.rotation.x = Math.PI / 2;
  return mesh;
}

export function paint(w: number, h: number, draw: (ctx: CanvasRenderingContext2D) => void) {
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  draw(canvas.getContext("2d")!);
  const tex = new T.CanvasTexture(canvas);
  tex.colorSpace = T.SRGBColorSpace;
  tex.anisotropy = 8;
  return tex;
}
export function print(
  g: T.Object3D,
  text: string,
  color: string,
  width: number,
  x: number,
  y: number,
  z: number,
) {
  const tex = paint(1024, 256, (ctx) => {
    ctx.fillStyle = color;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.font = "800 205px Manrope";
    ctx.letterSpacing = "-7px";
    ctx.fillText(text, 512, 128, 992);
  });
  return place(
    g,
    new T.PlaneGeometry(width, width / 4),
    new T.MeshBasicMaterial({ map: tex, transparent: true, depthWrite: false }),
    x,
    y,
    z,
  );
}

// A procedural cyclorama and high-dynamic-range strip lights. Bright and
// dark flags reflected in the same object describe the radii of its edges.
export function studio(renderer: T.WebGLRenderer) {
  const room = new T.Scene();
  room.background = paint(1440, 1080, (ctx) => {
    const wash = ctx.createLinearGradient(0, 0, 780, 1080);
    wash.addColorStop(0, "#d4e5eb");
    wash.addColorStop(0.48, "#fffff9");
    wash.addColorStop(1, "#ecede7");
    ctx.fillStyle = wash;
    ctx.fillRect(0, 0, 1440, 1080);
  });
  const pixels = new Float32Array(768 * 384 * 4);
  for (let j = 0; j < 384; j++)
    for (let i = 0; i < 768; i++) {
      const x = i / 768,
        y = j / 384;
      const grad = 0.16 + 0.74 * y;
      const key = x > 0.55 && x < 0.82 && y > 0.61 && y < 0.78 ? 5.7 : 0;
      const strip = x > 0.19 && x < 0.25 && y > 0.31 && y < 0.89 ? 4.1 : 0;
      const back = x > 0.38 && x < 0.49 && y > 0.42 && y < 0.48 ? 3.8 : 0;
      const panel = x > 0.89 && x < 0.91 && y > 0.3 && y < 0.85 ? 7.1 : 0;
      const dark = (y > 0.46 && y < 0.57) || (x < 0.17 && y < 0.82) || (x > 0.66 && x < 0.71);
      const source = (dark ? 0.035 : grad) + key;
      pixels.set(
        [
          source + 0.69 * strip + back + panel,
          source + 0.93 * strip + 0.84 * back + panel,
          source + strip + 0.63 * back + panel,
          1,
        ],
        (j * 768 + i) * 4,
      );
    }
  const light = new T.DataTexture(pixels, 768, 384, T.RGBAFormat, T.FloatType);
  light.mapping = T.EquirectangularReflectionMapping;
  light.needsUpdate = true;
  const generator = new T.PMREMGenerator(renderer);
  room.environment = generator.fromEquirectangular(light).texture;
  generator.dispose();
  light.dispose();
  room.environmentIntensity = 0.82;
  const key = new T.DirectionalLight(0xfff4da, 2.35);
  key.position.set(4, 9, 6);
  room.add(key);
  const fill = new T.DirectionalLight(0xbbeaff, 1.75);
  fill.position.set(-6, 2, -4);
  room.add(fill);
  return room;
}

export function shadow(room: T.Scene) {
  const map = paint(256, 256, (ctx) => {
    const fade = ctx.createRadialGradient(128, 128, 0, 128, 128, 128);
    fade.addColorStop(0, "#1c253984");
    fade.addColorStop(0.54, "#2b344f31");
    fade.addColorStop(1, "#39586400");
    ctx.fillStyle = fade;
    ctx.fillRect(0, 0, 256, 256);
  });
  const plane = place(
    room,
    new T.PlaneGeometry(4.3, 1),
    new T.MeshBasicMaterial({ map, transparent: true, opacity: 0.48, depthWrite: false }),
  );
  return plane;
}
