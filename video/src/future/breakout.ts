import * as T from "three";
import { smooth, clamp, width, height } from "../timeline";
import { tau, vec } from "./studio";

// The last raster on the curved display stays attached to its glass. Each
// face takes its own part of that texture through a rigid-body transform.
// The scene behind it is sampled again through the moving surface.
const vertex = `
varying vec2 origin;
varying vec3 eye;
varying vec3 n;
void main(){
  vec4 v=modelViewMatrix*vec4(position,1.);
  gl_Position=projectionMatrix*v;
  eye=normalize(-v.xyz);
  n=normalize(normalMatrix*normal);
  origin=uv;
}`;
const fragment = `
uniform sampler2D crt;
uniform sampler2D beyond;
uniform float lift;
uniform vec2 resolution;
varying vec2 origin;
varying vec3 eye;
varying vec3 n;
void main(){
  vec3 normal=normalize(n);
  vec2 uv=gl_FragCoord.xy/resolution;
  float cosine=abs(dot(normal,normalize(eye)));
  float edge=pow(1.-cosine,3.);
  vec2 ray=uv+normal.xy*(.072+.095*edge);
  vec2 split=(normal.xy+.24*normalize(uv-.5))*.013;
  vec3 lit=vec3(texture2D(beyond,ray+split).r,texture2D(beyond,ray).g,texture2D(beyond,ray-split).b);
  vec3 reflection=reflect(-eye,normal);
  float stripe=smoothstep(.77,.85,sin(11.*reflection.y+4.*reflection.x));
  vec3 glaze=mix(vec3(1.,.19,.026),vec3(.003,.71,.84),smoothstep(.14,.88,uv.x));
  vec3 coating=mix(glaze*.51,glaze+vec3(.43,.38,.25),stripe);
  vec3 clear=lit*mix(vec3(.50,.78,.82),vec3(.91,.96,.98),cosine)+coating*(edge+.13);
  vec3 signal=texture2D(crt,origin).rgb;
  vec3 rgb=mix(signal,clear,lift);
  rgb+=lift*pow(max(0.,dot(reflection,normalize(vec3(-.3,.87,.39)))),90.)*1.5;
  gl_FragColor=vec4(rgb,1.);
  #include <colorspace_fragment>
}`;

function source(canvas: HTMLCanvasElement) {
  const tex = new T.CanvasTexture(canvas);
  tex.colorSpace = T.SRGBColorSpace;
  tex.minFilter = T.LinearFilter;
  tex.generateMipmaps = false;
  return tex;
}

export function breakout(renderer: T.WebGLRenderer, tube: HTMLCanvasElement) {
  const panes = new T.Scene();
  const eye = new T.PerspectiveCamera((2 * Math.atan(1.5 / 4) * 180) / Math.PI, 4 / 3, 0.05, 20);
  eye.position.z = 4;
  const backing = document.createElement("canvas");
  backing.width = width;
  backing.height = height;
  const ctx = backing.getContext("2d")!;
  const crt = source(tube),
    beyond = source(backing);
  const pieces: {
    mesh: T.Mesh;
    home: T.Vector3;
    velocity: T.Vector3;
    spin: T.Vector3;
    delay: number;
    lift: { value: number };
  }[] = [];
  const rim = new T.MeshStandardMaterial({
    color: 0x8cdade,
    metalness: 0.65,
    roughness: 0.12,
    emissive: 0x224448,
  });
  panes.add(new T.HemisphereLight(0xfffafa, 0x698ca4, 1.7));
  const sun = new T.DirectionalLight(0xffffff, 3.2);
  sun.position.set(-3, 4, 2);
  panes.add(sun);
  function panel(points: T.Vector2[], i: number) {
    const centre = points.reduce((a, p) => a.add(p), new T.Vector2()).multiplyScalar(1 / points.length);
    const home = vec(centre.x, centre.y, 0);
    const shape = new T.Shape(points.map((p) => p.clone().sub(centre)));
    const geo = new T.ExtrudeGeometry(shape, {
      depth: 0.019,
      bevelSegments: 2,
      bevelThickness: 0.002,
      bevelSize: 0.002,
      steps: 1,
    });
    geo.translate(0, 0, -0.021);
    const uv = geo.getAttribute("uv"),
      pos = geo.getAttribute("position");
    for (let j = 0; j < uv.count; j++)
      uv.setXY(j, (pos.getX(j) + home.x) / 4 + 0.5, (pos.getY(j) + home.y) / 3 + 0.5);
    const lift = { value: 0 };
    const shader = new T.ShaderMaterial({
      vertexShader: vertex,
      fragmentShader: fragment,
      uniforms: {
        crt: { value: crt },
        beyond: { value: beyond },
        resolution: { value: new T.Vector2(width, height) },
        lift,
      },
    });
    const mesh = new T.Mesh(geo, [shader, rim]);
    panes.add(mesh);
    const direction = home.clone().normalize();
    const strength = 2.9 + 1.4 * Math.sin(i * 71.25);
    const velocity = direction.multiplyScalar(strength);
    velocity.z = 3.46 + Math.cos(i * 79.1);
    const spin = vec(Math.sin(i * 74.7) * 3.1, Math.cos(i * 13.71) * 3.2, Math.sin(i * 0.7) * 1.3);
    pieces.push({ mesh, home, velocity, spin, delay: Math.min(10, home.length() * 5.1), lift });
  }
  const sectors = 19;
  // Staggered radial fracture lines all meet at the last cursor.
  const ring = [0, 0.23, 0.58, 1.07, 1.84, 3.74].map((radius, j) =>
    Array.from({ length: sectors }, (_, i) => {
      const angle =
        (tau * i) / sectors + 0.102 * Math.sin(i * 42.85) + 0.054 * Math.sin(i * 3.2 + j * 4.67);
      const r = radius * (1 + 0.18 * Math.sin(i * 8.1 + j * 17.23));
      return new T.Vector2(Math.cos(angle) * r, Math.sin(angle) * r);
    }),
  );
  for (let j = 0; j < ring.length - 1; j++)
    for (let i = 0; i < sectors; i++) {
      const q = (i + 1) % sectors;
      const a = ring[j][i],
        b = ring[j + 1][i],
        c = ring[j + 1][q],
        d = ring[j][q];
      panel([a, b, c], pieces.length);
      if (j > 0) panel([a, c, d], pieces.length);
    }
  return (age: number) => {
    ctx.drawImage(renderer.domElement, 0, 0);
    crt.needsUpdate = true;
    beyond.needsUpdate = true;
    for (const { mesh, home, velocity, spin, delay, lift } of pieces) {
      const t = clamp((age - delay) / 25);
      const v = t * (0.53 + 0.47 * t);
      mesh.position.copy(home).addScaledVector(velocity, v);
      mesh.position.y -= t * t * 0.66;
      mesh.rotation.set(t * spin.x, t * spin.y, t * spin.z);
      mesh.scale.setScalar(1 - 0.87 * smooth((t - 0.42) / 0.58));
      mesh.visible = t < 0.99;
      lift.value = smooth(t * 2.9) * 0.95;
    }
    renderer.autoClear = false;
    renderer.clearDepth();
    renderer.render(panes, eye);
    renderer.autoClear = true;
  };
}
