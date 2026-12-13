import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { stills } from "../src/timeline.ts";

mkdirSync("out", { recursive: true });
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
