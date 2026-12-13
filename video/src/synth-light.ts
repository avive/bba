// A sky dome and its reflection share a world-space sun. All passes
// run in floating point until the final shoulder and display transform.
export const skyVertex = `
varying vec2 coord;
void main() {
  coord=uv;
  gl_Position=vec4(position.xy,1.,1.);
}`;

const optics = `
uniform mat3 gaze;
uniform float age;
uniform float focal;
uniform vec3 eye;
varying vec2 coord;
vec3 ray(vec2 uv){
  return gaze*vec3((uv-.5)*vec2(1.33333333,1.),-focal);
}
float hash(vec2 p){
  vec3 v=fract(vec3(p.xyx)*vec3(.1031,.1030,.0973));
  v+=dot(v,v.yzx+33.33);
  return fract((v.x+v.y)*v.z);
}
float noise2(vec2 p) {
  vec2 f=fract(p),v=f*f*(3.-2.*f),b=floor(p);
  return mix(mix(hash(b),hash(b+vec2(1,0)),v.x),mix(hash(b+vec2(0,1)),hash(b+1.),v.x),v.y);
}
float saturate(float a){return clamp(a,0.,1.);}
const vec3 dusk=vec3(.83,.012,.18), amber=vec3(1.,.23,.023);
const vec3 rose=vec3(.85,.006,.48), ice=vec3(.002,.62,1.);
const vec3 indigo=vec3(.018,.005,.095);
`;

export const skyFragment =
  optics +
  `
float wisps(vec2 p){
  float n=0.,a=.48;
  for(int i=0;i<5;i++){
    n+=a*noise2(p);
    p=p*2.07+vec2(9.1,2.13);
    a*=.53;
  }
  return n;
}
vec3 sky(vec3 dir) {
  vec2 q=vec2(dir.x,abs(dir.y))/max(-dir.z,.01);
  vec2 hit=eye.xy+dir.xy/(-dir.z)*(213.+eye.z);
  vec2 sun=(vec2(hit.x,abs(hit.y))-vec2(0.,32.))/34.;
  float r=length(sun);
  float arc=length((q-vec2(0.,.06))*vec2(.64,1.));
  vec3 col=mix(indigo*.23,vec3(.08,.008,.32),exp(-arc*5.1));
  col+=vec3(.71,.009,.33)*exp(-arc*7.8);
  col+=vec3(.93,.093,.047)*exp(-q.y*14.);
  col+=vec3(.7,.12,.012)*exp(-q.y*85.);
  // Several scales of combed cloud just above the mountain crests.
  vec2 c=q*vec2(4.,90.)+vec2(eye.z*.003,13.);
  float cirrus=wisps(c+vec2(0.,.88*noise2(c*.46)));
  col+=mix(rose,amber,exp(-q.y*16.))*smoothstep(.53,.79,cirrus)*.35*exp(-q.y*4.);
  col+=vec3(.06,.005,.10)*pow(wisps(q*vec2(6.,19.)),2.);
  vec2 stars=q*65.;
  vec2 pt=floor(stars);
  vec2 delta=fract(stars)-.11-.78*vec2(hash(pt),hash(pt+2.12));
  float sparkle=smoothstep(.88,1.,hash(pt+7.1));
  col+=sparkle*vec3(.64,.83,1.)*exp(-dot(delta,delta)*310.)*smoothstep(.14,.49,q.y);
  // The phosphor bands open up as the two riders approach the disc.
  float halo=exp(-max(0.,r-1.)*2.9);
  col+=mix(vec3(.70,.002,.119),vec3(.81,.108,.002),saturate(sun.y+.42))*halo;
  float v=clamp(.5+.5*sun.y,0.,1.);
  vec3 disk=mix(rose*1.38,vec3(1.68,.084,.01),smoothstep(.04,.51,v));
  disk=mix(disk,vec3(1.8,.98,.033),smoothstep(.42,.88,v));
  disk=mix(disk,vec3(3.8,2.48,1.25),smoothstep(.83,1.,v));
  float strip=sin((v*14.1+.5)*6.2831853);
  float notch=1.-smoothstep(.075,.66,v);
  float gap=1.-smoothstep(-1.20,-1.045,strip-notch*1.58);
  float edge=max(fwidth(r),.0005);
  float diskMask=1.-smoothstep(1.-edge,1.+edge,r);
  vec3 cut=mix(vec3(.065,.002,.12),dusk*.43,saturate(v*2.1));
  col=mix(col,mix(disk,cut,gap),diskMask);
  col+=vec3(.66,.21,.04)*exp(-abs(r-1.)*74.);
  return col;
}
void main() {
  gl_FragColor=vec4(sky(ray(coord)),1.);
}
`;

export const roadFragment =
  optics +
  `
uniform sampler2D view;
float grid(float x, float w) {
  float delta=abs(fract(x+.5)-.5);
  float fw=max(fwidth(x),.00002);
  return (1.-smoothstep(w-fw*.45,w+fw*.8,delta))*min(1.,w*1.95/fw)*(1.-smoothstep(.17,.56,fw));
}
float bar(float distance, float scale) {
  return 1.-smoothstep(scale,scale+max(.00001,fwidth(distance)),abs(distance));
}
void main(){
  vec3 dir=ray(coord);
  vec3 sky=texture2D(view,coord).rgb;
  vec3 col=sky;
  if(dir.y<-.0001) {
    vec3 point=eye-dir*(eye.y/dir.y);
    vec2 p=point.xz;
    float depth=eye.z-point.z;
    // Rough speculars stretch vertically along the glazed paving.
    float grain=noise2(coord*vec2(205.,780.))-.5;
    float water=noise2(p*vec2(1.2,25.))-.5;
    float grit=grain+water;
    vec2 uv=coord+vec2(grit*1.2,water)*.004;
    vec3 sheen=textureLod(view,uv,1.4).rgb*.44 + textureLod(view,uv,3.3).rgb*.32+textureLod(view,uv,5.5).rgb*.24;
    float fresnel=.055+.35*exp(4.4*dir.y);
    float side=smoothstep(6.,10.,abs(p.x));
    vec3 lane=mix(vec3(.004,.001,.028),indigo,.17+.58*side);
    col=lane+sheen*fresnel*max(.2,1.+.3*grit);
    // The 80 columns on the tube unfold at one vanishing point.
    vec2 g=p/2.35;
    float minor=max(grid(g.x,.0042),grid(g.y,.0061));
    float major=max(grid(.5*g.x,.004),grid(.5*g.y,.004));
    float shimmer=exp(-depth*.027);
    vec3 ink=mix(vec3(.19,.045,1.9),vec3(1.8,.012,.52),smoothstep(0.,1.,depth/27.));
    float stripe=bar(abs(p.x)-7.05,.025)+bar(abs(p.x)-7.26,.016);
    col+=ink*(minor*.81+major*1.08)*(.47+.89*shimmer);
    col+=mix(ice,rose,smoothstep(-2.,2.,p.x))*(stripe*2.+.26*exp(-abs(abs(p.x)-7.05)*6.))*(.23+.77*shimmer);
    col+=vec3(.37,.006,.08)*exp(-abs(p.x)*.46)*min(1.,depth*.033);
    col=mix(col,vec3(.90,.105,.19),.32*smoothstep(58.,200.,depth));
    col=mix(sky,col,smoothstep(-213.,-187.,point.z));
  }
  gl_FragColor=vec4(col,1.);
}`;

export const gradeFragment =
  optics +
  `
uniform sampler2D tube;
uniform sampler2D image;
uniform vec2 sunCentre;

vec3 film(vec2 uv) {
  vec3 scene=texture2D(image,uv).rgb;
  vec3 bloom=textureLod(image,uv,2.5).rgb*.18+
             textureLod(image,uv,4.2).rgb*.22+
             textureLod(image,uv,6.2).rgb*.29;
  vec3 light=scene+bloom*.34;
  // A narrow crown on luminous edges, before the wider scattering above.
  light+=.36*max(vec3(0.),textureLod(image,uv,2.8).rgb-.32);
  vec3 rgb=pow(1.-exp(-light*1.62),vec3(.72));
  float v=dot(uv-.5,uv-.5);
  return rgb*(1.-v*.55);
}
void main() {
  vec2 uv=coord;
  vec2 grid=vec2(80.,25.);
  vec2 pixel=(floor(uv*grid)+.5)/grid;
  vec2 toSun=(uv-sunCentre)*vec2(1.333333,1.);
  float radius=length(toSun);
  float d=length((pixel-vec2(.5,.74))*vec2(.78,.94))+.045*hash(floor(uv*grid));
  float unlock=smoothstep(-.12,.16,age*.031-d-.10);
  vec3 crt=texture2D(tube,uv).rgb;
  vec2 at=mix(pixel,uv,smoothstep(.03,.92,unlock));
  vec3 col=mix(crt,film(at),unlock);
  col+=.19*vec3(1.,.25,.05)*sin(3.14159*unlock);
  // The cursor opens through the sun. The first light inside is the
  // terminal's own set of characters on their way into hyperspace.
  float punch=smoothstep(195.,212.,age);
  float hole=punch*1.07;
  float square=mix(max(abs(toSun.x),abs(toSun.y)),radius,smoothstep(.0,.44,punch));
  float gate=1.-smoothstep(hole-.014,hole+.015,square);
  float reveal=smoothstep(195.,198.,age);
  float pilot=max(abs(toSun.x),abs(toSun.y));
  col=mix(col,vec3(.04,.02,.18),smoothstep(143.,184.,age)*(1.-smoothstep(.019,.021,pilot)));
  col=mix(col,vec3(.21,1.,.79),smoothstep(143.,180.,age)*(1.-smoothstep(.012,.014,pilot)));
  float ignition=smoothstep(180.,195.,age)*(1.-smoothstep(195.,208.,age));
  col+=ignition*vec3(1.,.48,.19)*exp(-radius*10.)*.85*smoothstep(.015,.028,pilot);
  col=mix(col,crt,gate*reveal);
  col+=vec3(.25,.55,.64)*exp(-abs(square-hole)*104.)*reveal;
  gl_FragColor=vec4(col,1.);
}`;
