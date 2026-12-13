// One display pass, offline. The texture's mip levels supply a soft halo
// without smearing the foreground. The aperture grille resolves in close-up.
const fragment = `#version 300 es
precision highp float;
uniform sampler2D phosphor;
uniform vec2 size;
uniform float zoom;
uniform float drive;
out vec4 color;
vec3 bloom(vec2 uv, float level){
  vec2 r = vec2(exp2(level)*.49)/size;
  return .25*(textureLod(phosphor,uv+r,level).rgb +
              textureLod(phosphor,uv-r,level).rgb +
              textureLod(phosphor,uv+vec2(-r.x,r.y),level).rgb +
              textureLod(phosphor,uv+vec2(r.x,-r.y),level).rgb);
}
void main(){
  vec2 p = 2. * gl_FragCoord.xy / size - 1.;
  p.y *= -1.;
  vec2 curve = p * (0.97 + 0.048 * p.yx * p.yx + 0.022 * dot(p,p));
  vec2 pull = curve * (1. - drive * (.32 - .16*dot(p,p)));
  vec2 uv = .5 + .5 * pull / zoom;
  vec2 shift = vec2(.64/size.x,0.) * (1. + .25 * dot(p,p));
  vec3 beam = vec3(texture(phosphor,uv-shift).r, texture(phosphor,uv).g, texture(phosphor,uv+shift).b);
  vec3 halo = .15*bloom(uv,2.25) + .11*bloom(uv,3.8) + .04*bloom(uv,5.3);
  float scan = .916 - .084*cos(6.2831853*uv.y*400.);
  vec3 aperture = cos(6.2831853 * (uv.x*480. + vec3(0.,.333,.667)));
  float strength = mix(.035,.31,smoothstep(1.,8.,zoom));
  vec3 light = beam * (1. + aperture * strength) * scan + halo * (.42 + .58*(1.-beam));
  // The grille resolves into separate glowing slots as the camera moves in.
  float macro = smoothstep(1.5,9.,zoom);
  vec3 slots = pow(.5+.5*aperture,vec3(1.7));
  float gap = smoothstep(.01,.13,abs(fract(uv.y*400.)-.5));
  light = mix(light,beam*(.36+1.20*slots)*(.52+.48*gap)+.50*halo,macro);
  light += drive * (1.5*halo + .095*textureLod(phosphor,uv,6.5).rgb);
  // Last of the sunset and the cyan lane lights in the glass.
  vec3 warm=vec3(light.r,.56*light.r+.51*light.g,light.b*.4);
  vec3 cool=vec3(.5*light.r,.55*light.g+.55*light.b,light.b);
  float dye=drive*smoothstep(.05,.32,abs(light.r-light.b));
  light=mix(light,mix(cool,warm,smoothstep(-.11,.16,light.r-light.b)),dye*.57);
  float edge = max(abs(curve.x),abs(curve.y));
  float falloff = 1. - .19 * pow(dot(p,p)*.5,2.);
  // A long, very faint studio reflection running up the left shoulder of the tube.
  vec3 sheen = vec3(.036,.052,.085) * exp(-4.*dot(p+vec2(.78,.87),p+vec2(.78,.87)));
  vec3 glass = (light * falloff + sheen + vec3(.002,.008,.017));
  color = vec4(mix(vec3(.012,.015,.031),glass,1.-smoothstep(.975,1.025,edge/zoom)),1.);
}`;

export function display(canvas: HTMLCanvasElement) {
  const gl = canvas.getContext("webgl2", { alpha: false, preserveDrawingBuffer: true, antialias: false });
  if (!gl) throw Error("WebGL2 missing. Render with --gl=angle or --gl=swangle.");
  const program = gl.createProgram()!;
  for (const [kind, source] of [
    [
      gl.VERTEX_SHADER,
      `#version 300 es
    void main(){
      vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);
      gl_Position=vec4(p,0.,1.);
    }`,
    ],
    [gl.FRAGMENT_SHADER, fragment],
  ] as const) {
    const shader = gl.createShader(kind)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader)!);
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program)!);
  gl.useProgram(program);
  gl.uniform2f(gl.getUniformLocation(program, "size"), canvas.width, canvas.height);
  const zoom = gl.getUniformLocation(program, "zoom");
  const drive = gl.getUniformLocation(program, "drive");
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const image = document.createElement("canvas");
  image.width = canvas.width;
  image.height = canvas.height;
  const ctx = image.getContext("2d", { alpha: false })!;
  ctx.scale(4, 4);
  return {
    ctx,
    canvas,
    draw(magnification: number, speed: number) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.uniform1f(zoom, magnification);
      gl.uniform1f(drive, speed);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
}
