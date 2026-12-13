import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { edits, homeFrames } from "../src/home-cut.ts";
import { fps, start } from "../src/timeline.ts";

// Keep the actual modem frequencies and the pitch of the bell. The
// link and the melody would both change key with simple resampling.
const rate = 48000;
const stride = 4; // signed 16-bit stereo
const frame = (stride * rate) / fps;
const input = readFileSync("out/dial.s16le");
if (input.length !== start.end * frame) throw Error("Render the full stereo soundtrack before exporting");
const mix = Buffer.alloc(homeFrames * frame);
for (const { source, until, output, duration, tempo } of edits) {
  const length = duration * frame;
  const audio = input.subarray(source * frame, until * frame);
  if (tempo === 1) {
    audio.copy(mix, output * frame);
    continue;
  }
  const effect =
    tempo > 2 ? "atempo=" + Math.sqrt(tempo) + ",atempo=" + Math.sqrt(tempo) : "atempo=" + tempo;
  // Pad before time stretching so the final window includes the key
  // at the end of each hold. Trim every section at an exact sample.
  const args = ["-f", "s16le", "-ar", String(rate), "-ac", "2"];
  const samples = execFileSync(
    "ffmpeg",
    ["-v", "error", ...args, "-i", "pipe:0", "-af", "apad=pad_dur=0.12," + effect, ...args, "pipe:1"],
    { input: audio, maxBuffer: audio.length + rate * stride },
  );
  if (samples.length < length) throw Error("Incomplete soundtrack at frame " + output);
  samples.copy(mix, output * frame, 0, length);
}
// Fade the two edges of a splice for two milliseconds to avoid a click.
const ramp = Math.round(rate * 0.002);
for (const { output } of edits.slice(1)) {
  for (let i = 0; i < ramp; i++)
    for (const channel of [0, 2]) {
      for (const offset of [i, -i - 1]) {
        const index = output * frame + stride * offset + channel;
        mix.writeInt16LE(Math.round((mix.readInt16LE(index) * i) / ramp), index);
      }
    }
}
writeFileSync("out/home.s16le", mix);
