import { atSourceFrame, homeFrames } from "./home-cut";
import { activity } from "./future/activity";
import { endcard } from "./future/endcard";
import "@fontsource/manrope/latin-800.css";
import { useLayoutEffect, useRef, useState } from "react";
import {
  Composition,
  registerRoot,
  useCurrentFrame,
  delayRender,
  continueRender,
  cancelRender,
} from "remotion";
import { width, height, fps, smooth, start, networkFrames } from "./timeline";
import { Terminal } from "./terminal";
import { display } from "./glass";
import { drive } from "./jump";
import { synthwave } from "./synthwave";
import { scene } from "./scenes";
import { stage } from "./future/stage";

function DialIn({ home }: { home: boolean }) {
  const clockFrame = useCurrentFrame();
  const frame = home ? atSourceFrame(clockFrame) : clockFrame;
  const canvas = useRef<HTMLCanvasElement>(null);
  const monitor = useRef<ReturnType<typeof display> | null>(null);
  const flight = useRef<ReturnType<typeof synthwave> | null>(null);
  const future = useRef<ReturnType<typeof stage> | null>(null);
  const iris = useRef<HTMLCanvasElement | null>(null);
  const [waiting] = useState(() => delayRender("Local Manrope wordmark"));
  const signalled = useRef(false);
  const [ready, setReady] = useState(false);
  useLayoutEffect(() => {
    document.fonts
      .load("800 96px Manrope")
      .then(() => setReady(true))
      .catch(cancelRender);
  }, []);
  useLayoutEffect(() => {
    if (!ready) return;
    const out = canvas.current!.getContext("2d", { alpha: false })!;
    if (!monitor.current) {
      const tube = document.createElement("canvas");
      tube.width = width;
      tube.height = height;
      monitor.current = display(tube);
    }
    const crt = monitor.current;
    // Hold the last mosaic while the new camera lifts off. When the sun
    // opens, the rays inside it come from the original cell animation.
    if (frame < start.breakout + 36 || frame >= start.end - 10) {
      const clock = frame < start.end - 10 ? Math.min(frame, start.breakout) : frame;
      const terminalFrame =
        clock < start.flight || clock >= start.end - 10
          ? clock
          : start.freeze + Math.max(14, clock - start.jump);
      crt.draw(
        scene(new Terminal(crt.ctx, terminalFrame, home ? clockFrame : undefined)),
        drive(clock - start.jump),
      );
    }
    if (frame >= start.breakout && frame < start.end - 10) {
      const shots = (future.current ??= stage(crt.canvas));
      const journey = frame - start.crowd;
      const enter = smooth(journey / 26),
        exit = smooth((journey - 284) / 23);
      if (enter < 1 || exit > 0) {
        const studioFrame = journey >= 284 ? frame - networkFrames : frame;
        shots.render(studioFrame - start.breakout, journey < 26 ? enter : 0);
        out.drawImage(shots.canvas, 0, 0);
      }
      if (enter > 0 && exit < 1) {
        shots.agents(journey);
        out.save();
        out.globalAlpha = 1 - exit;
        if (enter < 1) {
          // The studio recedes inside the aperture while the outer ranks
          // come into view. Clip the overlay, never the underlying shot.
          const matte = (iris.current ??= document.createElement("canvas"));
          if (matte.width !== width) {
            matte.width = width;
            matte.height = height;
          }
          const ctx = matte.getContext("2d")!;
          ctx.globalCompositeOperation = "source-over";
          ctx.drawImage(shots.canvas, 0, 0);
          ctx.globalCompositeOperation = "destination-in";
          const r = 1000 - 1180 * enter;
          const mask = ctx.createRadialGradient(720, 540, Math.max(0, r), 720, 540, Math.max(0.1, r + 175));
          mask.addColorStop(0, "#0000");
          mask.addColorStop(1, "#000");
          ctx.fillStyle = mask;
          ctx.fillRect(0, 0, width, height);
          out.drawImage(matte, 0, 0);
        } else out.drawImage(shots.canvas, 0, 0);
        out.restore();
        activity(out, journey);
      }
      endcard(out, frame - start.close);
    } else if (frame >= start.flight && frame < start.jump + 48) {
      const pass = (flight.current ??= synthwave(crt.canvas));
      out.drawImage(pass(frame - start.flight), 0, 0);
    } else out.drawImage(crt.canvas, 0, 0);
    if (!signalled.current) {
      signalled.current = true;
      continueRender(waiting);
    }
  }, [frame, ready, waiting, home, clockFrame]);
  return <canvas width={width} height={height} ref={canvas} />;
}

registerRoot(() => (
  <>
    <Composition
      id="home-film"
      component={DialIn}
      defaultProps={{ home: true }}
      width={width}
      height={height}
      fps={fps}
      durationInFrames={homeFrames}
    />
    <Composition
      id="dial-in"
      defaultProps={{ home: false }}
      component={DialIn}
      width={width}
      height={height}
      fps={fps}
      durationInFrames={start.end}
    />
  </>
));
