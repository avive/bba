import * as T from "three";
import { rounded, vec } from "./future/studio";
import { smooth } from "./timeline";

const vertex = `
varying vec3 point,normalDir,local;
void main() {
  local=position;
  normalDir=mat3(modelMatrix)*normal;
  vec4 p=modelMatrix*vec4(position,1.);
  point=p.xyz;
  gl_Position=projectionMatrix*viewMatrix*p;
}`;
const chrome = `
varying vec3 point,normalDir,local;
uniform vec3 tint;
uniform float part;
void main() {
  vec3 n=normalize(normalDir);
  vec3 view=normalize(cameraPosition-point);
  vec3 r=reflect(-view,n);
  float fresnel=max(0.,1.-abs(dot(n,view)));
  vec3 col=vec3(.016,.004,.057);
  float sky=r.y+.15*sin(r.x*8.);
  float strip=exp(-abs(sky-.15)*11.);
  col+=mix(vec3(.037,.002,.12),vec3(.88,.13,.12),exp(-abs(sky-.32)*7.));
  col+=vec3(.42,.83,1.)*strip+vec3(.09,.13,.29)*max(0.,-r.y);
  if(part==1.){
    vec2 p=local.xy;
    float edge=max(abs(p.y)/.45,abs(p.x)/.78);
    float flap=p.y+.13-abs(p.x)*.66;
    float fold=min(abs(flap),abs(p.y+.04+.54*abs(p.x))+max(0.,flap+.02));
    float seam=1.-smoothstep(.021,.036,fold);
    col*=.12+.24*step(0.,flap);
    col+=mix(tint,vec3(1.,.79,.5),.4)*pow(max(.0,dot(r,vec3(.18,.1,1.))),24.)*.18;
    col+=tint*(seam*2.+.13*exp(-abs(flap)*7.));
    col+=tint*smoothstep(.88,.98,edge)*1.4;
  }
  if(part==2.) col=tint*2.5;
  col+=vec3(1.,.64,.64)*pow(fresnel,2.1);
  gl_FragColor=vec4(col,1.);
}`;

function envelope(tint: T.Vector3) {
  const g = new T.Group();
  const material = (part: number) =>
    new T.ShaderMaterial({
      vertexShader: vertex,
      fragmentShader: chrome,
      uniforms: { tint: { value: tint }, part: { value: part } },
    });
  const metal = material(0),
    light = material(2);
  rounded(g, 1.88, 1.17, 0.43, 0.17, metal);
  rounded(g, 1.67, 1.02, 0.25, 0.105, light, 0, 0, 0.115);
  rounded(g, 1.6, 0.96, 0.12, 0.059, material(1), 0, 0, 0.222);
  for (const side of [-1, 1]) {
    rounded(g, 0.12, 0.53, 0.27, 0.052, light, side * 0.921, 0, -0.044);
    for (let i = 0; i < 3; i++)
      rounded(g, 0.143, 0.056, 0.29, 0.02, metal, side * 0.928, (i - 1) * 0.14, -0.048);
  }
  return g;
}

const ribbonVertex = `
attribute vec2 along;
varying vec2 uvRibbon;
void main(){
  uvRibbon=along;
  gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);
}`;
const ribbonFragment = `
uniform vec3 tint;
uniform float age;
varying vec2 uvRibbon;
void main(){
  float t=uvRibbon.x;
  float x=uvRibbon.y;
  float w=abs(x);
  float a=exp(-w*w*5.);
  float bands=pow(.5+.5*cos(x*37.+t*5.),12.);
  float packet=pow(.5+.5*sin(32.*t-age*.48),8.);
  vec3 color=tint*(.47+1.3*bands+.68*packet)*a;
  color+=vec3(1.,.93,.68)*1.78*exp(-w*w*135.);
  gl_FragColor=vec4(color,(1.-t*t)*(.94-.46*t)*smoothstep(.0,.069,t)*(1.-smoothstep(191.,199.,age)));
}`;

// The lead pair keep the jersey colours. Mirror their exact poses in
// the road and keep each light ribbon on the route already travelled.
export function messages(position: (age: number) => T.Vector3) {
  const root = new T.Scene();
  const updates = [-1, 1].map((side) => {
    const tint = side < 0 ? vec(0.003, 1.05, 1.1) : vec(1.22, 0.051, 0.34);
    const packet = envelope(tint);
    root.add(packet);
    const path = (time: number) => {
      const camera = position(time);
      const pass = smooth((time - 65) / 53) * Math.PI;
      const into = smooth((time - 127) / 46);
      const merge = smooth((time - 153) / 38);
      const enter = smooth((time - 20) / 23);
      const x = side * (3.85 + 0.6 * Math.sin(time * 0.079) + 6 * (1 - enter)) * Math.cos(pass);
      const y =
        1.37 + enter * 0.28 + Math.sin(pass) * (2.54 + side * 1.97) + 0.32 * Math.sin(time * 0.105 + side);
      return vec(
        (camera.x * 0.84 + x) * (1 - merge),
        y * (1 - into) +
          (camera.y + Math.max(0, 32 - camera.y) * 0.57 + side * 2.9 * Math.sin(Math.PI * into)) * into,
        camera.z - 12.8 - 1.38 * Math.sin(time * 0.087 + side) - side * 1.6 - 11 * merge,
      );
    };
    const samples = 76;
    const pos = new T.BufferAttribute(new Float32Array(samples * 6), 3);
    const marks: number[] = [],
      indices: number[] = [];
    for (let j = 0; j < samples; j++) {
      const i = j * 2;
      marks.push(j / (samples - 1), -1, j / (samples - 1), 1);
      if (j) indices.push(i - 2, i - 1, i, i - 1, i + 1, i);
    }
    const trail = new T.BufferGeometry();
    trail.setAttribute("position", pos);
    trail.setAttribute("along", new T.Float32BufferAttribute(marks, 2));
    trail.setIndex(indices);
    const plasma = new T.ShaderMaterial({
      uniforms: { tint: { value: tint }, age: { value: 0 } },
      vertexShader: ribbonVertex,
      fragmentShader: ribbonFragment,
      depthWrite: false,
      blending: T.AdditiveBlending,
      side: T.DoubleSide,
      transparent: true,
    });
    plasma.forceSinglePass = true;
    const wake = new T.Mesh(trail, plasma);
    wake.frustumCulled = false;
    root.add(wake);
    return (age: number) => {
      const enter = smooth((age - 22) / 18);
      const leave = 1 - smooth((age - 170) / 18);
      const p = path(age);
      const velocity = path(age + 1)
        .sub(path(age - 1))
        .normalize();
      const roll = -velocity.x * 0.79 + 0.17 * Math.sin(age * 0.056 + side);
      packet.position.copy(p);
      packet.scale.setScalar(enter * leave);
      packet.rotation.set(-0.15 - 0.42 * velocity.y, -velocity.x * 0.65, roll, "YXZ");
      packet.visible = enter * leave > 0.001;
      wake.visible = age > 22 && age < 198;
      plasma.uniforms.age.value = age;
      for (let j = 0; j < samples; j++) {
        const t = j / (samples - 1);
        const sample = age - 40 * t;
        const a = path(sample);
        a.y -= 0.32 * enter * leave;
        const span = 0.82 * enter * (1 - 0.42 * t) * (1 - smooth((sample - 171) / 24));
        const twist = roll + 1.8 * t * Math.sin(age * 0.07);
        const x = span * Math.cos(twist),
          y = span * Math.sin(twist);
        pos.setXYZ(2 * j, a.x - x, a.y - y, a.z + 0.06);
        pos.setXYZ(2 * j + 1, a.x + x, a.y + y, a.z + 0.06);
      }
      pos.needsUpdate = true;
      tint.set(
        side < 0 ? 0.003 : 1.22,
        side < 0 ? 1.05 : 0.051 + 0.38 * smooth((age - 113) / 57),
        side < 0 ? 1.1 - 0.46 * smooth((age - 117) / 46) : 0.34 * (1 - 0.7 * smooth((age - 113) / 57)),
      );
    };
  });
  return (renderer: T.WebGLRenderer, camera: T.Camera, age: number, reflection: boolean) => {
    if (reflection) for (const update of updates) update(age);
    root.scale.y = reflection ? -1 : 1;
    renderer.autoClear = false;
    renderer.render(root, camera);
    renderer.autoClear = true;
  };
}
