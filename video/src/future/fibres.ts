import * as T from "three";
import { vec } from "./studio";

// Each filament carries one row of the transmission. It has an address in
// the bundle, a point along the route and a spoke to settle onto at the hub.
const vertex = `
uniform float clock,fold,packet;
uniform vec3 a,b,c,d;
uniform mat4 wheel;
attribute float route;
varying vec3 radiance;
varying float opacity;
void main(){
  float t=position.x;
  float id=position.y;
  float q=1.-t;
  vec3 p=q*q*q*a+3.*t*q*q*b+3.*t*t*q*c+t*t*t*d;
  vec3 tangent=normalize(q*q*(b-a)+2.*q*t*(c-b)+t*t*(d-c));
  vec3 up=normalize(cross(tangent,vec3(0.,0.,1.)));
  vec3 binormal=cross(tangent,up);
  float phase=id*2.3999632 + t*(6.+route*2.)+clock*.016;
  float spread=sqrt(fract(id*.61803));
  float radius=.052+sin(t*3.14159265)*(.28+route*.54+.18*sin(t*10.+clock*.031));
  p+=spread*radius*(up*sin(phase)+binormal*cos(phase));
  float theta=6.2831853*floor(id/8.)/24.;
  float dist=.18+t*1.60;
  vec4 spoke=wheel*vec4(dist*cos(theta),dist*sin(theta),.086*sin(phase),1.);
  p=mix(p,spoke.xyz,fold);
  vec3 copper=vec3(.94,.182,.003);
  vec3 aqua=vec3(.001,.40,.36);
  float u=clamp(t+.24*sin(phase),0.,1.);
  vec3 base=mix(copper,aqua,smoothstep(.23,.76,u));
  float wave=pow(.5+.5*cos(phase+clock*.012),5.);
  float signal=exp(-900.*pow(abs(t-packet)+.00001,2.));
  float sub=exp(-2600.*pow(abs(fract(4.*t-clock*.022+id*.003)-.5)+.00001,2.));
  radiance=mix(base,vec3(.035,.088,.105),smoothstep(.25,.88,spread)*.61);
  radiance*=.72;
  radiance+=vec3(.3,.46,.42)*wave+vec3(1.,.78,.36)*signal+sub*.52;
  opacity=(.88+.12*wave+.3*signal)*(1.-.65*fold);
  gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
}`;
const fragment = `
varying vec3 radiance;
varying float opacity;
void main(){
 gl_FragColor=vec4(radiance,opacity);
 #include <colorspace_fragment>
}`;
export function fibres() {
  const data: number[] = [];
  const routes: number[] = [];
  for (let n = 0; n < 192; n++) {
    for (let j = 0; j < 128; j++) {
      data.push(j / 128, n, 0, (j + 1) / 128, n, 0);
      routes.push(n % 5 === 0 ? 1 : 0, n % 5 === 0 ? 1 : 0);
    }
  }
  const geo = new T.BufferGeometry();
  geo.setAttribute("position", new T.Float32BufferAttribute(data, 3));
  geo.setAttribute("route", new T.Float32BufferAttribute(routes, 1));
  const u = {
    clock: { value: 0 },
    fold: { value: 0 },
    packet: { value: 0 },
    a: { value: vec(0, 0, 0) },
    b: { value: vec(0, 0, 0) },
    c: { value: vec(0, 0, 0) },
    d: { value: vec(0, 0, 0) },
    wheel: { value: new T.Matrix4() },
  };
  const mat = new T.ShaderMaterial({
    uniforms: u,
    vertexShader: vertex,
    fragmentShader: fragment,
    transparent: true,
    depthWrite: false,
  });
  const lines = new T.LineSegments(geo, mat);
  lines.frustumCulled = false;
  return {
    lines,
    update(clock: number, fold: number, packet: number, a: T.Vector3, d: T.Vector3, wheel: T.Object3D) {
      u.a.value.copy(a);
      u.d.value.copy(d);
      u.b.value.copy(a).add(vec(2.7, 1.98 + 0.25 * Math.sin(clock * 0.041), 1.65));
      u.c.value.copy(d).add(vec(-2.7, -1.98, -0.68));
      u.clock.value = clock;
      u.fold.value = fold;
      u.packet.value = packet;
      wheel.updateMatrixWorld();
      u.wheel.value.copy(wheel.matrixWorld);
      return new T.CubicBezierCurve3(u.a.value, u.b.value, u.c.value, u.d.value).getPoint(packet);
    },
  };
}
