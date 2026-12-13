import { messages } from "./synth-messages";
import * as T from "three";
import { width, height, smooth } from "./timeline";
import { vec } from "./future/studio";
import { skyVertex, skyFragment, roadFragment, gradeFragment } from "./synth-light";
import { road } from "./synth-road";

// One camera, one view of the valley and the same geometry reflected
// below the road. The second pass places the grid over the reflections.
export function synthwave(tube: HTMLCanvasElement) {
  const canvas = document.createElement("canvas");
  const renderer = new T.WebGLRenderer({
    canvas,
    antialias: false,
    alpha: false,
    preserveDrawingBuffer: true,
  });
  renderer.setSize(width, height, false);
  const camera = new T.PerspectiveCamera(56, width / height, 0.06, 640);
  const screen = new T.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  const texture = new T.CanvasTexture(tube);
  texture.generateMipmaps = false;
  texture.minFilter = T.LinearFilter;
  const target = () =>
    new T.WebGLRenderTarget(width, height, {
      type: T.HalfFloatType,
      minFilter: T.LinearMipMapLinearFilter,
      generateMipmaps: true,
      samples: 4,
    });
  const view = target(),
    image = target();
  const uniforms = {
    tube: { value: texture },
    view: { value: view.texture },
    image: { value: image.texture },
    age: { value: 0 },
    focal: { value: 0.95 },
    gaze: { value: new T.Matrix3() },
    sunCentre: { value: new T.Vector2() },
    eye: { value: camera.position },
  };
  function plane(fragmentShader: string) {
    const mat = new T.ShaderMaterial({
      vertexShader: skyVertex,
      fragmentShader,
      uniforms,
      depthWrite: false,
      depthTest: false,
    });
    const mesh = new T.Mesh(new T.PlaneGeometry(2, 2), mat);
    mesh.frustumCulled = false;
    mesh.renderOrder = -2;
    return mesh;
  }
  const world = new T.Scene(),
    pavement = new T.Scene(),
    finish = new T.Scene();
  const valley = road();
  const mirror = valley.clone();
  mirror.scale.y = -1;
  world.add(plane(skyFragment), valley, mirror);
  pavement.add(plane(roadFragment));
  finish.add(plane(gradeFragment));
  const position = (age: number) => {
    const t = Math.min(age / 1.085, 195);
    const u = t / 180;
    const advance = 0.35 * t + 0.0016 * t * t + 52 * u ** 4;
    const bank = smooth((t - 20) / 40) * (1 - smooth((t - 116) / 47));
    const rise = smooth((t - 109) / 75);
    const slide = Math.sin((t - 27) * 0.046);
    const x = bank * slide * 2.15;
    const y = 1.31 + 3.34 * smooth((t - 12) / 48) - 3.05 * smooth((t - 62) / 48) + 30.4 * rise;
    return vec(x, y, -advance);
  };
  const traffic = messages(position);
  function sample(age: number) {
    const t = Math.min(age / 1.085, 195);
    const bank = smooth((t - 20) / 40) * (1 - smooth((t - 116) / 47));
    const rise = smooth((t - 109) / 75);
    camera.position.copy(position(age));
    const { y, z } = camera.position;
    camera.fov = 56 + bank * 7 - 7 * rise;
    camera.updateProjectionMatrix();
    // The first disc sits over the half-block sun at column 41, row 6.
    const align = 1 - smooth((t - 9) / 36);
    const pitch =
      -0.097 * align - 0.061 * Math.sin(Math.PI * smooth((t - 10) / 88)) + 0.12 * Math.sin(Math.PI * rise);
    camera.lookAt(-0.86 * align, y + pitch * 43, z - 43);
    camera.rotateZ(bank * 0.088 * Math.sin((t - 41) * 0.047));
    camera.updateMatrixWorld();
    uniforms.gaze.value.setFromMatrix4(camera.matrixWorld);
    uniforms.focal.value = 0.5 / Math.tan((camera.fov * Math.PI) / 360);
    uniforms.age.value = age;
    const sun = vec(0, 32, -213).project(camera);
    uniforms.sunCentre.value.set(0.5 + 0.5 * sun.x, 0.5 + 0.5 * sun.y);
    renderer.setRenderTarget(view);
    renderer.render(world, camera);
    traffic(renderer, camera, age, true);
    renderer.setRenderTarget(image);
    renderer.render(pavement, screen);
    traffic(renderer, camera, age, false);
    renderer.setRenderTarget(null);
    renderer.render(finish, screen);
  }
  // Integrate a 180 degree shutter in three subframes. The same time
  // drives the camera, both messages, each reflection and the lighting.
  const film = document.createElement("canvas");
  film.width = width;
  film.height = height;
  const mix = film.getContext("2d", { alpha: false })!;
  return (age: number) => {
    texture.needsUpdate = true;
    for (const [i, offset] of [-1 / 6, 0, 1 / 6].entries()) {
      sample(age + offset);
      mix.globalAlpha = 1 / (i + 1);
      mix.drawImage(canvas, 0, 0);
    }
    return film;
  };
}
