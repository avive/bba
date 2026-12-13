import { useLayoutEffect, useRef } from "react";
import { Composition, registerRoot, useCurrentFrame } from "remotion";
import { width, height, fps, start } from "./timeline";
import { Terminal } from "./terminal";
import { display } from "./glass";
import { drive } from "./jump";
import { scene } from "./scenes";

function DialIn() {
  const frame = useCurrentFrame();
  const canvas = useRef<HTMLCanvasElement>(null);
  const monitor = useRef<ReturnType<typeof display> | null>(null);
  useLayoutEffect(() => {
    const crt = (monitor.current ??= display(canvas.current!));
    crt.draw(scene(new Terminal(crt.ctx, frame)), drive(frame - start.jump));
  }, [frame]);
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
