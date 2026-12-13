import { swarm } from "./swarm";
import { network } from "./network";
import { letterPosition } from "./endcard";
import * as T from "three";
import { height, smooth, width } from "../timeline";
import { gold, mint, shadow, studio, vec } from "./studio";
import { agent, answerChip } from "./agent";
import { fibres } from "./fibres";
import { breakout } from "./breakout";
import { roadWheel } from "./wheel";

export function stage(tube: HTMLCanvasElement) {
  const canvas = document.createElement("canvas");
  const renderer = new T.WebGLRenderer({
    canvas,
    alpha: false,
    antialias: true,
    preserveDrawingBuffer: true,
  });
  renderer.setSize(width, height, false);
  renderer.transmissionResolutionScale = 0.75;
  const room = studio(renderer);
  const field = network(room);
  const sunrise = new T.DirectionalLight(0xff565e, 1);
  sunrise.position.set(-6, 0.4, 1);
  const neon = new T.DirectionalLight(0x11ddff, 1);
  neon.position.set(6, -2, 0.5);
  room.add(sunrise, neon);
  const landing = letterPosition();
  const fracture = breakout(renderer, tube);
  const camera = new T.PerspectiveCamera(32, width / height, 0.1, 80);
  const luca = agent(gold, "@luca", 1),
    nova = agent(mint, "@nova", -1);
  const line = fibres();
  const wheel = roadWheel();
  const fly = swarm();
  const chip = answerChip();
  const shade1 = shadow(room),
    shade2 = shadow(room),
    contact = shadow(room);
  room.add(luca.group, nova.group, chip, line.lines, wheel);
  const centre = vec(0, 0, 0);
  return {
    canvas,
    agents(age: number) {
      fly(renderer, age);
    },
    render(age: number, retreat: number) {
      const flight = 0.49 * smooth((age - 35) / 21) + 0.51 * smooth((age - 74) / 19);
      const unfold = smooth((age - 81) / 56);
      const fold = smooth((age - 102) / 44);
      const dolly = smooth(age / 47);
      sunrise.intensity = 3.7 * (1 - smooth((age - 7) / 89));
      neon.intensity = 2.4 * (1 - smooth((age - 13) / 84));
      const clock = age * 0.045;
      const dock = smooth((age - 154) / 38);

      const targetHeight = 2 * 10.3 * Math.tan((16 * Math.PI) / 180);
      const enter = 1 - dolly;
      const leave = unfold * unfold;
      const cameraX = 1.5 * Math.sin(age * 0.028 - 1) * (1 - fold);
      camera.position.set(
        cameraX,
        0.7 * Math.cos(clock * 0.43) * (1 - fold),
        11.8 - 5.5 * enter - 1.7 * fold + 32 * retreat,
      );
      camera.lookAt(-1.31 * enter, 0.72 * enter, 0);
      luca.group.position.set(
        -2.48 - leave * 3.7,
        1.05 + 0.17 * Math.sin(clock) + leave * 1.5,
        0.18 * Math.cos(clock) - leave * 1.3,
      );
      nova.group.position.set(
        2.48 + leave * 4.3,
        -1.12 + 0.16 * Math.cos(clock * 1.2) - leave * 1.6,
        0.1 - leave,
      );
      luca.group.rotation.set(
        0.15 + 0.05 * Math.sin(clock),
        0.53 + 0.11 * Math.cos(clock * 0.7),
        -0.13 - 0.1 * Math.sin(clock * 0.8),
      );
      nova.group.rotation.set(
        -0.09 + 0.09 * Math.cos(clock),
        -0.5 + 0.13 * Math.sin(clock),
        0.14 + 0.06 * Math.cos(clock),
      );
      luca.eyes.scale.y = 1 - 0.89 * Math.exp(-(((age - 45) / 1.6) ** 2));
      nova.eyes.scale.y = 1 - 0.89 * Math.exp(-(((age - 98) / 1.6) ** 2));
      luca.eyes.position.x = 0.06 + 0.068 * flight;
      nova.eyes.position.x = -0.09 - 0.048 * (1 - flight);
      shade1.position.set(-2.2 - leave * 4, -2.62, -0.12);
      shade2.position.set(2.49 + leave * 4, -2.62, 0);
      shade1.material.opacity = 0.14 * (1 - leave);
      shade2.material.opacity = 0.4 * (1 - leave);
      contact.position.set(0, -2.34, 0);
      contact.material.opacity = 0.58 * fold * (1 - dock);
      wheel.position.set(
        0.16 * (1 - fold) + (((landing.hubX - width / 2) * targetHeight) / height) * dock,
        (((height / 2 - landing.hubY) * targetHeight) / height) * dock,
        -0.2,
      );
      wheel.scale.setScalar(
        Math.max(0.0001, smooth((age - 94) / 44)) *
          (1 - dock + dock * ((landing.radius * targetHeight) / height / 2.08)),
      );
      wheel.rotation.set(
        -0.19 * (1 - fold),
        1.17 - 0.89 * smooth((age - 97) / 55) - 0.28 * dock,
        age * 0.041,
        "YXZ",
      );
      wheel.visible = age >= 95 && age < 204;
      const p = line.update(
        age,
        fold,
        flight,
        luca.jack.getWorldPosition(centre.clone()),
        nova.jack.getWorldPosition(centre.clone()),
        wheel,
      );
      line.lines.visible = age < 149;
      chip.position.copy(p);
      chip.position.z += 1.05;
      chip.scale.setScalar(Math.max(0.0001, smooth((age - 30) / 17) * (1 - smooth((age - 80) / 18))));
      chip.rotation.set(0.13 * Math.sin(clock), 0.32 * (0.5 - flight), 0.14 * Math.sin(0.045 * age - 2.1));
      chip.visible = age >= 30 && age < 98;
      field(renderer, camera, age);
      renderer.render(room, camera);
      if (age < 36) fracture(age);
    },
  };
}
