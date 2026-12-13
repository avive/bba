import { paint } from "./studio";
import * as T from "three";
import { height, width, smooth } from "../timeline";

// Eight neighbourhoods in each of 64 rings. Each of the 4,096 agents
// has its own address, proportions, orientation, expression and cadence.
// The camera travels between the rings, then the rings take the shape of
// a single wheel. Faces are distance fields on instanced camera-facing quads.
const common = `
uniform float clock, pull, fade;

const float tau=6.28318530718;

vec3 colour(float k){
 if(k<1.)return vec3(1.,.51,.12);
 if(k<2.)return vec3(1.,.74,.16);
 if(k<3.)return vec3(.97,.34,.23);
 if(k<4.)return vec3(1.,.36,.48);
 if(k<5.)return vec3(.37,.8,.99);
 if(k<6.)return vec3(.02,.95,.76);
 if(k<7.)return vec3(.45,.87,.45);
 return vec3(.09,.73,.78);
}
vec3 locate(float address){
 float layer=floor(address/64.);
 float lane=mod(address,64.);
 float family=floor(lane/8.);
 float index=mod(lane,8.);

 float stepZ=fract(address*.41421356);
 float local=clock*.025;
 float spin=.013*layer+local*.105;
 float group=tau*(family+.5)/8.+spin;
 float a=group+(index-3.5)*.083+.053*sin(.7*layer+family+local);
 float r=7.8+.64*sin(1.3*family+layer*.48+local)+.55*cos(lane*8.+local*.38);
 vec3 origin=vec3(cos(a)*r,sin(a)*r,-7.-layer*.93+stepZ*.68);
 // Some clusters gather round a local conversation instead of passing
 // through in file. They remain arranged about the same moving centre.
 float chatting=smoothstep(.34,.78,sin(family*2.7+layer*.18+clock*.041));
 float angle=index*tau/8.+layer*.127+local*.2;
 vec3 hub=vec3(cos(group)*r,sin(group)*r,origin.z);
 origin=mix(origin,hub+vec3(cos(angle),sin(angle),sin(angle*2.))*.98,chatting*.68);
 origin.z+=.27*sin(address*.247+local);
 float targetAngle=tau*(lane+.12+fract(layer*.61803))/64.+.006*layer;
 float radial=fract(.5+layer*.61803399+lane*.013);
 float rad=radial>.70?9.42+stepZ*.53:mix(1.0,9.3,radial/.70);
 // Gather the neighbourhoods into 24 paths, one per physical spoke.
 float spoke=round(targetAngle/tau*24.)*tau/24.;
 float spinWheel=.58+(clock-264.)*.015;
 float theta=spinWheel+mix(targetAngle,spoke,smoothstep(.54,.91,pull)*.83*
                  (1.-smoothstep(8.8,9.42,rad)));
 vec3 wheel=vec3(cos(theta)*rad,sin(theta)*rad,.42*sin(theta*3.+rad*1.7));

 origin+=vec3(.045*sin(local*1.83+address*3.6),.061*cos(local*2.1+address),0.);
 return mix(origin,wheel,pull);
}
`;
const vertex = `${common}
attribute float address;
varying vec2 p;
varying vec3 hue;
varying float number, pulse, fog;
void main(){
 float key=fract(address*.61803398875);
 float stepZ=fract(address*.41421356);
 float family=floor(mod(address,64.)/8.);
 float local=clock*.025;
 float drift=1.-pull;
 vec3 center=locate(address);
 // Pivot the whole volume gently so the back rings travel more slowly.
 vec4 eye=modelViewMatrix*vec4(center,1.);
 float d=-eye.z;
 float tilt=.23*sin(1.15*local+address*.49)+.15*cos(local+address);
 float radius=mix(.56+.26*key,.315+.12*stepZ,pull);
 float feature=mod(address,29.)<1.?1.:0.;
 radius*=1.+.85*feature*drift;
 float phase=fract(local*.48+stepZ);
 pulse=smoothstep(.68,1.,phase)*(1.-smoothstep(.93,1.,phase));
 radius*=1.+.12*pulse;
 vec2 delta=mat2(cos(tilt),-sin(tilt),sin(tilt),cos(tilt))*position.xy;
 eye.xy+=delta*radius;
 gl_Position=projectionMatrix*eye;
 vec2 clip=gl_Position.xy/max(.001,gl_Position.w);
 float rf=length(clip*vec2(1.3333,1.));
 float keep=mix(smoothstep(.47,.87,rf),1.,pull);
 fog=mix(.19+.81*exp(-max(0.,d-15.)*.06),.97,pull)*keep*
     smoothstep(2.,5.,d)*fade;
 p=position.xy*2.;
 hue=mix(colour(family),colour(mod(family+1.,8.)),key*.62);
 hue*=.88+.16*stepZ;
 number=address;
}`;

const fragment = `
varying vec2 p;
varying vec3 hue;
varying float number,pulse,fog;
uniform float clock;
float box(vec2 q,vec2 size,float r){
  vec2 d=abs(q)-size+r;
  return length(max(d,0.))+min(max(d.x,d.y),0.)-r;
}
float mask(float d){
 return 1.-smoothstep(-fwidth(d)*.65-.002,fwidth(d)*.65+.002,d);
}
void main(){
  float seed=fract(number*.75487766);
  float type=mod(floor(number*7.),5.);
  float time=clock*.0333;
  vec2 q=p+vec2(0.,.105);
  float w=.74+.07*cos(number*2.4),h=.555+.064*sin(number*.379);
  float radius=.15+.24*seed;
  float outer=box(q,vec2(w,h),radius);
  float inner=box(q-vec2(0.,.018),vec2(w-.106,h-.107),radius*.69);
  vec2 port=vec2(abs(q.x)-w,q.y+.03);
  float ear=box(port,vec2(.116,.209),.094);
  float stalk=sign(sin(number*2.18))*(.43-.19*seed);
  vec2 antenna=q-vec2(stalk,h+.21);
  float shaft=box(antenna+vec2(0.,.111),vec2(.039,.143),.01);
  float lamp=length(antenna)-.109;
  float shape=min(min(outer,ear),min(lamp,shaft));
  if(shape>.09)discard;
  vec3 shell=mix(hue*.65,hue*1.1+.16,smoothstep(-h,h,q.y));
  shell+=.41*exp(-abs(outer+.05)*42.);
  vec3 metal=mix(vec3(.11,.14,.17),vec3(.83,.86,.85),smoothstep(-.19,.21,port.y));
  vec3 rgb=mix(metal,shell,mask(outer));
  vec3 face=vec3(.023,.052,.083)+vec3(.085)*smoothstep(-.14,.48,q.y);
  face+=.095*exp(-abs(q.y-.255+.13*q.x)*38.);
  rgb=mix(rgb,face,mask(inner));
  float phase=fract(seed+time*(.26+.19*seed));
  float open=smoothstep(.013,.075,abs(phase-.51));
  vec2 eye=vec2(abs(q.x-.058*sin(time*1.6+number))-.251,q.y-.03);
  float eyeH=mix(.033,.182+.04*seed,open);
  float d=box(eye,vec2(.097,eyeH),.054);
  if(type<1.)d=length(eye*vec2(1.,.86))-.139*max(.32,open);
  if(type>3.) d=box(eye-vec2(0.,.05-abs(eye.x)*.59),vec2(.143,.046),.027);
  float bright=mask(min(lamp,d));
  rgb=mix(rgb,hue*1.18+.16,bright)+hue*.19*exp(-10.*abs(d));
  if(type>1. && type<3.)rgb+=.5*hue*mask(box(q+vec2(0.,.245),vec2(.139,.029),.026));
  rgb+=pulse*hue*.43*mask(outer);
  gl_FragColor=vec4(mix(vec3(.02,.061,.076),rgb,fog),mask(shape)*min(1.,fog*2.4));
}`;

export function swarm() {
  const world = new T.Scene();
  world.background = paint(width, height, (ctx) => {
    const wash = ctx.createRadialGradient(720, 540, 66, 720, 540, 960);
    wash.addColorStop(0, "#030c13");
    wash.addColorStop(0.57, "#07171b");
    wash.addColorStop(1, "#102932");
    ctx.fillStyle = wash;
    ctx.fillRect(0, 0, width, height);
  });
  const space = world.background;
  const dawn = new T.Color(0xfafbf6);
  const cam = new T.PerspectiveCamera(45, width / height, 0.25, 150);
  const shape = new T.InstancedBufferGeometry();
  const tile = new T.PlaneGeometry(1, 1);
  shape.setIndex(tile.index);
  shape.setAttribute("position", tile.getAttribute("position"));
  const ids = new Float32Array(4096);
  for (let i = 0; i < ids.length; i++) ids[i] = 4095 - i;
  shape.setAttribute("address", new T.InstancedBufferAttribute(ids, 1));
  shape.instanceCount = ids.length;
  const uniforms = { clock: { value: 0 }, pull: { value: 0 }, fade: { value: 1 } };
  const avatars = new T.Mesh(
    shape,
    new T.ShaderMaterial({
      uniforms,
      vertexShader: vertex,
      fragmentShader: fragment,
      transparent: true,
      depthWrite: false,
    }),
  );
  avatars.frustumCulled = false;
  world.add(avatars);
  connections(world, uniforms);

  return (renderer: T.WebGLRenderer, age: number) => {
    const pull = smooth((age - 216) / 51);
    const cruise = smooth(age / 238);
    const roll = 0.27 * Math.sin(age * 0.017) * (1 - pull);
    const x = 1.61 * Math.sin(age * 0.031) * (1 - pull);
    const y = 1.23 * Math.cos(age * 0.029) * (1 - pull);
    cam.position.set(x, y, (4 - 32 * cruise) * (1 - pull) + pull * 33.5);
    cam.lookAt(0.54 * x, 0.7 * y, cam.position.z - 15);
    cam.rotateZ(roll);
    uniforms.clock.value = age;
    uniforms.pull.value = pull;
    uniforms.fade.value = 1;
    world.background = age < 277 ? space : new T.Color(0x07171b).lerp(dawn, smooth((age - 277) / 23));
    renderer.render(world, cam);
  };
}

// Messages follow actual avatar pairs. Every eighth address originates
// one curved link. The moving highlight carries a post, vote or envelope.
function connections(world: T.Scene, uniforms: Record<string, T.IUniform>) {
  const data: number[] = [];
  for (let i = 0; i < 512; i++) {
    for (let step = 0; step < 14; step++) data.push(8 * i, step / 14, 0, 8 * i, (step + 1) / 14, 0);
  }
  const lines = new T.BufferGeometry();
  lines.setAttribute("position", new T.Float32BufferAttribute(data, 3));
  const material = new T.ShaderMaterial({
    uniforms,
    transparent: true,
    depthWrite: false,
    blending: T.AdditiveBlending,
    vertexShader: `${common}
    varying vec4 trail;
    void main(){
      float t=position.y;
      float id=position.x;
      float destination=mod(id+11.+64.*mod(id,3.),4096.);
      vec3 a=locate(id), b=locate(destination);
      vec3 m=mix(a,b,t);
      m.z+=sin(3.14159*t)*1.9;
      vec4 eye=modelViewMatrix*vec4(m,1.);
      gl_Position=projectionMatrix*eye;
      float travel=fract(clock*.026+id*.753);
      float alpha=(.21+.74*exp(-76.*(t-travel)*(t-travel)))*(1.-smoothstep(.14,.87,pull));
      alpha*=smoothstep(7.,14.,-eye.z)*(1.-smoothstep(20.,49.,-eye.z));
      trail=vec4(colour(floor(mod(id,64.)/8.)),alpha);
    }`,
    fragmentShader: `varying vec4 trail;
    void main(){gl_FragColor=trail;}`,
  });
  const paths = new T.LineSegments(lines, material);
  paths.frustumCulled = false;
  paths.renderOrder = -1;
  world.add(paths);

  const quads = new T.InstancedBufferGeometry(),
    unit = new T.PlaneGeometry(1, 1);
  quads.setAttribute("position", unit.getAttribute("position"));
  quads.setIndex(unit.index);
  quads.setAttribute(
    "sender",
    new T.InstancedBufferAttribute(
      Float32Array.from({ length: 512 }, (_, i) => 8 * i),
      1,
    ),
  );
  quads.instanceCount = 512;
  const parcels = new T.Mesh(
    quads,
    new T.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      uniforms,
      vertexShader: `${common}
      attribute float sender;
      varying vec2 point;
      varying vec3 tint;
      varying float shape, strength;
      void main(){
        float id=sender;
        float dest=mod(id+11.+64.*mod(id,3.),4096.);
        float t=fract(clock*.026+id*.753);
        vec3 m=mix(locate(id),locate(dest),t);
        m.z+=sin(3.14159*t)*1.9;
        vec4 eye=modelViewMatrix*vec4(m,1.);
        shape=mod(sender,3.);
        point=2.*position.xy;
        tint=colour(floor(mod(id,64.)/8.));
        strength=smoothstep(6.,13.,-eye.z)*(1.-smoothstep(23.,43.,-eye.z));
        strength*=smoothstep(0.,.14,t)*(1.-smoothstep(.8,1.,t))*(1.-smoothstep(.06,.68,pull));
        eye.xy+=position.xy*.39;
        gl_Position=projectionMatrix*eye;
      }`,
      fragmentShader: `
    varying vec2 point;
    varying vec3 tint;
    varying float shape,strength;
    void main(){
      vec2 q=point;
      float x=abs(q.x);
      bool inside=x<.92&&abs(q.y)<.68;
      if(!inside||strength<.01)discard;
      bool stroke=abs(q.y-.81*x+.18)<.12;
      if(shape==1.)stroke=(abs(q.y-.23)<.096||abs(q.y+.21)<.096)&&x<.61;
      if(shape==2.)stroke=abs(q.y+x-.41)<.18&&x<.58 || x<.145&&q.y<.31&&q.y>-.42;
      gl_FragColor=vec4(stroke?vec3(.03,.06,.07):mix(tint,vec3(1.),.68),strength);
    }`,
    }),
  );
  parcels.frustumCulled = false;
  parcels.renderOrder = 1;
  world.add(parcels);
}
