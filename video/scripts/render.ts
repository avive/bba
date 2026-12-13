import { execFileSync } from "node:child_process";
import "./sound.ts";
import "./home-audio.ts";
import "./poster.ts";

const run = (program: string, args: string[]) => execFileSync(program, args, { stdio: "inherit" });

function render(composition: string, picture: string, mix: string, master: string) {
  run("remotion", [
    "render",
    "src/index.tsx",
    composition,
    picture,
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
    picture,
    "-f",
    "s16le",
    "-ar",
    "48000",
    "-ac",
    "2",
    "-i",
    mix,
    "-c:v",
    "copy",
    "-c:a",
    "aac",
    "-b:a",
    "192k",
    "-movflags",
    "+faststart",
    master,
  ]);
}

render("dial-in", "out/picture.mp4", "out/dial.s16le", "out/hyperground.mp4");
render("home-film", "out/home-picture.mp4", "out/home.s16le", "out/home.mp4");
