import * as T from "three";
import { vec } from "./future/studio";

const mountainVertex = `
varying vec3 point;
varying vec3 sides;
attribute vec3 edge;
void main(){
  point=position;
  sides=edge;
  gl_Position=projectionMatrix*modelViewMatrix*vec4(point,1.);
}`;
const mountainFragment = `
varying vec3 point;
varying vec3 sides;
void main(){
  vec3 n=normalize(cross(dFdx(point),dFdy(point)));
  float rise=clamp(point.y/20.,0.,1.);
  float dist=length(point-cameraPosition);
  vec3 toSun=normalize(vec3(0.,32.,-213.)-point);
  vec3 view=normalize(cameraPosition-point);
  float rim=max(0.,1.-abs(dot(n,view)));
  float sun=max(0.,dot(n,toSun));
  vec3 ref=reflect(-view,n);
  float silk=pow(max(0.,dot(ref,toSun)),10.);
  vec3 haze=vec3(.26,.009,.30);
  vec3 lit=mix(vec3(.009,.001,.054),vec3(.17,.005,.34),sun*.6+rise*.22);
  lit+=vec3(1.,.094,.056)*silk;
  lit+=vec3(.12,.023,.34)*pow(rim,3.);
  vec3 a=sides/max(vec3(.00001),fwidth(sides));
  float wire=1.-smoothstep(.2,1.5,min(a.x,min(a.y,a.z)));
  vec3 hot=mix(vec3(.24,.014,.99),vec3(1.,.02,.28),rise);
  lit+=wire*hot*(.49+.82*pow(rim,3.));
  float fog=1.-exp(-max(0.,dist-26.)*.010);
  gl_FragColor=vec4(mix(lit,haze,fog),1.);
}`;

// Two ranges recede at different rates. The triangulation is shared
// along every ridge so neighbouring facets meet under the wire.
function mountains() {
  const positions: number[] = [],
    edges: number[] = [];
  const facet = (a: T.Vector3, b: T.Vector3, c: T.Vector3) => {
    positions.push(...a.toArray(), ...b.toArray(), ...c.toArray());
    edges.push(1, 0, 0, 0, 1, 0, 0, 0, 1);
  };
  for (const side of [-1, 1]) {
    const rows = Array.from({ length: 24 }, (_, i) =>
      Array.from({ length: 56 }, (_, j) => {
        const phase = side * 31 + i * 4.7 + j * 43.2;
        const s = i * 3.8;
        const x = 11 + s + 1.1 * Math.sin(phase);
        const z = j * 4.5 + Math.cos(phase * 3.3);
        const peak = Math.sin(z * 0.19 + side * 8 + s * 0.06) * 0.5 + 0.5;
        const swell = 0.51 + 0.28 * Math.sin(z * 0.07 + side) + 0.17 * Math.sin(s * 0.41 + z * 0.13);
        const h = (s * 0.35 + 3.8) * (swell + peak * 0.49 + 0.15 * Math.cos(phase));
        return vec(side * x, i === 0 ? -0.2 : h, -z);
      }),
    );
    for (let i = 1; i < rows.length; i++)
      for (let j = 1; j < rows[i].length; j++) {
        const a = rows[i - 1][j - 1],
          b = rows[i][j - 1],
          c = rows[i][j],
          d = rows[i - 1][j];
        if ((i + j) % 2 === 0) {
          facet(a, b, c);
          facet(c, d, a);
        } else {
          facet(a, b, d);
          facet(b, c, d);
        }
      }
  }
  const geo = new T.BufferGeometry();
  geo.setAttribute("position", new T.Float32BufferAttribute(positions, 3));
  geo.setAttribute("edge", new T.Float32BufferAttribute(edges, 3));
  return new T.Mesh(
    geo,
    new T.ShaderMaterial({
      vertexShader: mountainVertex,
      fragmentShader: mountainFragment,
      side: T.DoubleSide,
    }),
  );
}

const columnVertex = `
varying vec3 p,n;
void main(){
  p=(modelMatrix*vec4(position,1.)).xyz;
  n=mat3(modelMatrix)*normal;
  gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);
}`;
const columnFragment = `
varying vec3 p,n;
void main(){
  vec3 normal=normalize(n);
  vec3 view=normalize(cameraPosition-p);
  vec3 toSun=normalize(vec3(0.,32.,-213.)-p);
  vec3 refl=reflect(-view,normal);
  float v=min(1.,abs(dot(normal,view)));
  float dist=length(cameraPosition-p);
  vec3 t=p.x<0.?vec3(.003,.61,1.):vec3(1.,.003,.38);
  vec3 color=vec3(.006,.002,.029);
  color+=vec3(.058,.003,.089)*(.5+.5*refl.y);
  color+=vec3(.73,.075,.013)*pow(max(0.,dot(refl,toSun)),8.);
  color+=t*pow(1.-v,9.)*.44;
  color+=vec3(.15,.024,.023)*pow(max(0.,dot(normal,toSun)),3.);
  float chrome=pow(max(0.,1.-abs(refl.y-.14)),68.);
  color+=vec3(.9,.52,.19)*chrome;
  color*=.47;
  vec2 local=vec2(mod(-p.z-41.,12.)-6.,abs(p.y)-3.6);
  float radius=length(vec2(local.x,max(0.,local.y)));
  float theta=atan(max(.001,local.y),local.x);
  float bond=local.y>0. ? 19.*theta/3.14159265 : abs(local.y)*1.33;
  float key=abs(fract(bond+.5)-.5);
  float width=max(.003,min(.12,fwidth(bond)));
  float arc=1.-smoothstep(5.86,5.9,radius);
  color*=1.-.92*arc*(1.-smoothstep(.012,.012+width,key));
  color+=arc*t*.36*(1.-smoothstep(.009,.012+width,abs(key-.042)));
  color+=t*(.34*exp(-abs(radius-5.22)*6.)+.27*exp(-abs(radius-5.9)*23.));
  float pillar=abs(abs(local.x)-6.);
  color+=t*exp(-abs(pillar-.097)*41.)*.54;
  color+=vec3(.19,.42,.65)*exp(-abs(abs(p.y)-9.64)*32.);
  color+=t*exp(-abs(abs(p.y)-10.05)*6.)*.25;
  color=mix(color,vec3(.41,.014,.23),1.-exp(-dist*.006));
  gl_FragColor=vec4(color,1.);
}`;

function aqueduct() {
  const group = new T.Group();
  const arch = new T.Shape();
  // A semicircular opening cut from each twelve-unit bay.
  arch.moveTo(-6, 0);
  arch.lineTo(-5.15, 0);
  arch.lineTo(-5.15, 3.6);
  arch.absarc(0, 3.6, 5.15, Math.PI, 0, true);
  arch.lineTo(5.15, 0);
  arch.lineTo(6, 0);
  arch.lineTo(6, 10);
  arch.lineTo(-6, 10);
  arch.closePath();
  const clay = new T.ExtrudeGeometry(arch, {
    depth: 1.06,
    bevelSegments: 3,
    bevelSize: 0.054,
    bevelThickness: 0.06,
    curveSegments: 28,
  });
  clay.translate(0, 0, -0.53);
  clay.rotateY(Math.PI * 0.5);
  const metal = new T.ShaderMaterial({
    vertexShader: columnVertex,
    fragmentShader: columnFragment,
    side: T.DoubleSide,
  });
  for (const side of [-1, 1]) {
    const strip = new T.ShaderMaterial({
      fragmentShader:
        side < 0
          ? "void main(){gl_FragColor=vec4(.03,1.1,2.3,1.);}"
          : "void main(){gl_FragColor=vec4(1.9,.022,.39,1.);}",
    });
    const points = [vec(0, 0, -5.22)];
    for (let i = 0; i <= 44; i++)
      points.push(vec(0, 3.6 + Math.sin((Math.PI * i) / 44) * 5.22, -Math.cos((Math.PI * i) / 44) * 5.22));
    points.push(vec(0, 0, 5.22));
    const inset = new T.TubeGeometry(new T.CatmullRomCurve3(points), 92, 0.045, 6);
    for (let j = 0; j < 7; j++) {
      const x = side * 10.1,
        z = -47 - j * 12;
      const bay = new T.Mesh(clay, metal);
      bay.position.set(x, 0, z);
      group.add(bay);
      const edge = new T.Mesh(inset, strip);
      edge.position.set(x - side * 0.61, 0, z);
      group.add(edge);
    }
    const lip = new T.Mesh(new T.BoxGeometry(1.68, 0.26, 84), metal);
    lip.position.set(side * 10.1, 10.14, -83);
    group.add(lip);
    for (const y of [9.42, 10.34]) {
      const rail = new T.Mesh(new T.BoxGeometry(0.05, 0.048, 84), strip);
      rail.position.set(side * 9.32, y, -83);
      group.add(rail);
    }
  }
  return group;
}

export function road() {
  const root = new T.Group();
  root.add(mountains(), aqueduct());
  return root;
}
