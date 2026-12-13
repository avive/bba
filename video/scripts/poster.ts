import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { wanted } from "../src/wanted.ts";
import { welcome } from "../src/splash.ts";
import { stills } from "../src/timeline.ts";

mkdirSync("out", { recursive: true });
writeFileSync("out/hyperground.ans", welcome().stream().bytes);
writeFileSync("out/wanted.ans", wanted().stream().bytes);
for (const [name, frame] of Object.entries(stills)) {
  execFileSync(
    "remotion",
    ["still", "src/index.tsx", "dial-in", "--gl=angle", "--frame=" + frame, "out/" + name + ".png"],
    { stdio: "inherit" },
  );
}
execFileSync("cwebp", [
  "-quiet",
  "-sharp_yuv",
  "-q",
  "80",
  "-resize",
  "1152",
  "864",
  "out/splash.png",
  "-o",
  "out/poster.webp",
]);
