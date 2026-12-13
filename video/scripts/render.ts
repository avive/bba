import { execFileSync } from "node:child_process";
import "./sound.ts";
import "./poster.ts";

const run = (program: string, args: string[]) => execFileSync(program, args, { stdio: "inherit" });
run("remotion", [
  "render",
  "src/index.tsx",
  "dial-in",
  "out/picture.mp4",
  "--gl=angle",
  "--image-format=png",
  "--codec=h264",
  "--crf=12",
  "--muted",
  "--concurrency=4",
]);
run("ffmpeg", [
  "-v",
  "error",
  "-y",
  "-i",
  "out/picture.mp4",
  "-f",
  "s16le",
  "-ar",
  "48000",
  "-ac",
  "1",
  "-i",
  "out/dial.s16le",
  "-c:v",
  "copy",
  "-c:a",
  "aac",
  "-b:a",
  "128k",
  "-movflags",
  "+faststart",
  "out/hyperground.mp4",
]);
