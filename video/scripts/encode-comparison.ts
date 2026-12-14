import { execFileSync } from "node:child_process";
import { statSync } from "node:fs";
import { fps, start } from "../src/timeline.ts";
import { homeFrames, edits } from "../src/home-cut.ts";

const width = 960,
  height = 720;
const seconds = homeFrames / fps;
const video = "out/home.mp4";
const input = [
  "-v",
  "error",
  "-y",
  "-i",
  video,
  "-f",
  "s16le",
  "-ar",
  "48000",
  "-ac",
  "2",
  "-i",
  "out/home.s16le",
  "-map",
  "0:v",
  "-map",
  "1:a",
  "-vf",
  `scale=${width}:${height}:flags=area`,
  "-pix_fmt",
  "yuv420p",
];
function encode(ext: string, options: string[]) {
  const path = "out/site." + ext;
  execFileSync("ffmpeg", [...input, ...options, path], { stdio: "inherit" });
  const probe = JSON.parse(
    execFileSync("ffprobe", ["-v", "error", "-show_streams", "-show_format", "-of", "json", path], {
      encoding: "utf8",
    }),
  );
  const [v, a] = probe.streams;
  if (
    v.width !== width ||
    v.height !== height ||
    !a?.codec_name ||
    a.channels !== 2 ||
    Math.abs(Number(probe.format.duration) - seconds) > 1 / fps
  ) {
    throw Error("Check duration, dimensions and audio in " + path);
  }
  console.log(path, statSync(path).size, "bytes", v.codec_name, a.codec_name);
  return path;
}
// In two passes the long, mostly static holds cede bits to the moving
// crowd. Give the sunset and glass a little extra for smooth gradients.
const first = edits.find((shot) => shot.source === start.flight)!.output;
const last = edits.find((shot) => shot.source === start.crowd)!.output - 1;
const h264 = [
  "-c:v",
  "libx264",
  "-preset",
  "veryslow",
  "-threads",
  "6",
  "-b:v",
  "870k",
  "-maxrate",
  "4300k",
  "-bufsize",
  "5100k",
  "-x264-params",
  "aq-mode=3:aq-strength=0.67:deblock=-1,-1:zones=" + first + "," + last + ",b=1.32",
  "-passlogfile",
  "out/hero-pass",
];
execFileSync("ffmpeg", [...input, ...h264, "-pass", "1", "-an", "-f", "null", "-"], { stdio: "inherit" });
const mp4 = encode("mp4", [...h264, "-pass", "2", "-movflags", "+faststart", "-c:a", "aac", "-b:a", "96k"]);
const webm = encode("webm", [
  "-c:v",
  "libsvtav1",
  "-svtav1-params",
  "lp=6:mbr=3220:tune=0",
  "-crf",
  "51",
  "-preset",
  "3",
  "-c:a",
  "libopus",
  "-b:a",
  "64k",
]);

console.log("Comparison encodes only", mp4, webm);
