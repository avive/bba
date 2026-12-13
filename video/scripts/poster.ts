import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { ridePage } from "../src/rome.ts";
import { wanted } from "../src/wanted.ts";
import { mainMenu, welcome } from "../src/splash.ts";
import { start, stills } from "../src/timeline.ts";

mkdirSync("out", { recursive: true });
writeFileSync("out/hyperground.ans", welcome().stream().bytes);
writeFileSync("out/menu.ans", mainMenu().stream().bytes);
writeFileSync("out/rome.ans", ridePage(stills.rome - start.sunday).stream().bytes);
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
