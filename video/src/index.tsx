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
import { width, height, fps, start } from "./timeline";
import { Terminal } from "./terminal";
import { display } from "./glass";
import { drive } from "./jump";
import { scene } from "./scenes";
import { stage } from "./future/stage";

function DialIn() {
  const frame = useCurrentFrame();
  const canvas = useRef<HTMLCanvasElement>(null);
  const monitor = useRef<ReturnType<typeof display> | null>(null);
  const future = useRef<ReturnType<typeof stage> | null>(null);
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
    if (frame < start.breakout + 36 || frame >= start.end - 10) {
      const clock = frame < start.end - 10 ? Math.min(frame, start.breakout) : frame;
      crt.draw(scene(new Terminal(crt.ctx, clock)), drive(clock - start.jump));
    }
    if (frame >= start.breakout && frame < start.end - 10) {
      const shots = (future.current ??= stage(crt.canvas));
      shots.render(frame - start.breakout);
      out.drawImage(shots.canvas, 0, 0);
      endcard(out, frame - start.close);
    } else out.drawImage(crt.canvas, 0, 0);
    if (!signalled.current) {
      signalled.current = true;
      continueRender(waiting);
    }
  }, [frame, ready, waiting]);
  return <canvas width={width} height={height} ref={canvas} />;
}

registerRoot(() => (
  <Composition
    id="dial-in"
    component={DialIn}
    width={width}
    height={height}
    fps={fps}
    durationInFrames={start.end}
  />
));
