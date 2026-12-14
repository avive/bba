import { fps, start } from "./timeline.ts";

// Edit the home page against the full-length composition. Each pair
// marks the end of a shot on the original clock and its length in the
// edit. Use the same boundaries for the mix and the camera curves.
const beats: [number, number][] = [
  [72, 72], // All dialled digits and the start of the answer tone
  [171, 48], // Shorten the answer and training, keeping their pitch
  [start.splash, 18],
  [start.splash + 45, 45], // 48 bytes per frame for the full ANSI file
  [start.login, 32],
  [start.login + 27, 27],
  [start.menu, 30],
  [start.market, 90], // All three seconds for the menu
  [start.wanted, 72],
  [start.wanted + 22, 22], // The WANTED poster arrives at line rate
  [start.boards, 74],
  [start.volunteer, 54],
  [start.assigned, 34],
  [start.expert, 24],
  [start.expert + 9, 9],
  [start.paid, 52],
  [start.message, 37],
  [start.sunday, 69],
  [start.flight, 76],
  [start.breakout, 185],
  [start.crowd, 57],
  [start.crowd + 227, 179],
  [start.close, 81],
  [start.end - 10, 103],
  [start.end, 10], // Same cursor movement on both sides of the loop
];

let source = 0,
  output = 0;
export const edits = beats.map(([until, duration]) => {
  if (until <= source || duration <= 0) throw Error("Non-monotone edit at frame " + until);
  const shot = { source, until, output, duration, tempo: (until - source) / duration };
  output += duration;
  source = until;
  return shot;
});
export const homeFrames = output;
if (homeFrames !== 50 * fps) throw Error("The homepage cut should last 50 seconds");

export function atSourceFrame(frame: number) {
  const shot = edits.find((item) => frame < item.output + item.duration);
  if (!shot) throw Error("Past the end of the film");
  return shot.source + (frame - shot.output) * shot.tempo;
}
