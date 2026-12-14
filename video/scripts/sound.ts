// Keep the BBS centred in mono. The screen opens into stereo with the road.
// A pitched phrase grows out of the dialled number. No backing track.
import { mkdirSync, writeFileSync } from "node:fs";
import { mainMenu } from "../src/splash.ts";
import { bytesPerFrame } from "../src/vga.ts";
import { modem, connectedAt } from "../src/modem.ts";
import { fps, start, clamp, selection, networkFrames } from "../src/timeline.ts";

const rate = 48000;
const mix = new Float32Array((start.end * rate) / fps);
const side = new Float32Array(mix.length);
const tau = 2 * Math.PI;
const sine = (hz: number, t: number) => Math.sin(tau * hz * t);
let seed = 14400;
function noise() {
  seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
  return seed / 2147483648 - 1;
}
function sound(at: number, seconds: number, fn: (time: number) => number, pan = 0) {
  const offset = Math.round(at * rate);
  for (let i = 0; i < Math.round(seconds * rate) && offset + i < mix.length; i++) {
    const sample = fn(i / rate) * clamp((seconds - i / rate) * 120);
    mix[offset + i] += sample;
    side[offset + i] += pan * sample;
  }
}

let low = 0,
  dc = 0;
sound(0, connectedAt, (t) => {
  low += 0.36 * (modem(t) - low);
  dc += 0.033 * (low - dc);
  return 0.14 * Math.tanh(1.12 * (low - dc));
});
function key(frame: number, enter = false) {
  const pitch = enter ? 240 : 330 + noise() * 36;
  sound(
    frame / fps,
    0.084,
    (t) =>
      0.091 *
      (noise() * 0.8 * Math.exp(-345 * t) +
        sine(pitch, t) * Math.exp(-76 * t) +
        0.57 * sine(4.3 * pitch, t) * Math.exp(-163 * t)),
  );
  sound(frame / fps + 0.038, 0.049, (t) => 0.041 * (noise() + sine(pitch * 3, t)) * Math.exp(-150 * t));
}
for (const frame of [9, 10, 12, 14, 16, 17, 18, 19, 20, 21, 22]) key(frame);
for (const cut of [start.splash, start.login, start.menu]) key(cut - 1, true);
for (const frame of Object.values(selection)) key(frame, true);
for (let i = 0; i < 5; i++) key(start.login + 8 + i * 3.2);

for (let i = 0; i < 12; i++) key(start.market + i * 1.25);
for (let i = 0; i < 8; i++) key(start.market + 45 + i * 2.5);
for (let i = 0; i < 6; i++) key(start.message + 2 * i);

function bell(at: number, midi: number, gain: number) {
  const hz = 440 * 2 ** ((midi - 69) / 12);
  sound(at, 1.18, (t) => {
    const attack = clamp(t * 240);
    const color = 1.4 * Math.exp(-15 * t) * sine(2 * hz, t);
    return (
      gain * attack * Math.exp(-4.8 * t) * (Math.sin(tau * hz * t + color) + 0.25 * sine(2.01 * hz, t))
    );
  });
}
// Use the two frequencies of the digit 5 (770 and 1336 Hz) as the
// signature. Their half frequencies return at the keys and answers.
function chime(frame: number, notes: number[], gain: number) {
  for (const [i, hz] of notes.entries()) {
    const at = (frame + 2 * i) / fps;
    sound(
      at,
      0.52,
      (t) => gain * clamp(t * 350) * Math.exp(-9 * t) * (sine(hz, t) + 0.13 * sine(hz * 2.01, t)),
    );
  }
}
chime(Math.ceil(connectedAt * fps), [385, 668, 770], 0.072);
chime(start.login + 23, [668, 770], 0.055);
key(start.attempt);
chime(start.rejected, [330, 196], 0.067);
chime(start.volunteer, [385, 668], 0.055);
chime(start.assigned, [385], 0.044);
chime(start.expert, [668, 770], 0.053);
chime(start.paid + 7, [385, 668, 770, 1336], 0.052);
bell((start.paid + 9) / fps, 88, 0.042);
chime(start.message + 11, [770, 668], 0.052);
chime(start.market + 36, [385, 770], 0.055);
// Strike each note as the first bracket of its menu item reaches the terminal.
const menuBytes = mainMenu().stream().ends;
const menuClicks = [10, 12, 14].map(
  (row) => start.menu + Math.ceil(menuBytes[80 * row + 27] / bytesPerFrame) - 1,
);
for (const frame of [start.splash + 10, ...menuClicks, start.wanted + 8]) {
  sound(frame / fps, 0.07, (t) => 0.032 * (sine(480, t) + noise()) * Math.exp(-55 * t));
}

// A folded envelope closes with a dry click.
key(start.seal - 5, true);
key(start.seal + 8);
const rideSeconds = (start.freeze - start.sunday) / fps;
let rumble = 0;
sound(start.sunday / fps - 0.2, rideSeconds + 0.15, (t) => {
  rumble += 0.046 * (noise() - rumble);
  return 0.092 * rumble * clamp(t * 2) * clamp((rideSeconds + 0.15 - t) * 2);
});
for (const offset of [0.28, 0.47]) {
  sound(
    start.sunday / fps + offset,
    2.1,
    (t) =>
      0.056 *
      clamp(t * 340) *
      (Math.exp(-2.8 * t) * (sine(1306, t) + 0.65 * sine(1314, t)) +
        Math.exp(-7 * t) * (0.6 * sine(3386, t) + 0.3 * sine(4440, t))),
  );
}
for (let i = 0; i < (rideSeconds - 0.46) / 0.058; i++) {
  sound(start.sunday / fps + 0.24 + i * 0.058, 0.023, (t) => 0.023 * noise() * Math.exp(-224 * t));
}
// Carry the bell overtone into a short resolving phrase.
for (const [i, note] of [76, 83, 88, 86, 83, 79].entries())
  bell(start.sunday / fps + 0.84 + i * 0.43, note, 0.046);
// Four groups of three beats. Play the E minor bicycle-bell figure
// through detuned oscillators, opening the filter as the camera climbs.
// The last half beat leaves the modem alone with the cursor again.
const road = (start.flight + 6) / fps;
function hz(note: number) {
  return 440 * 2 ** ((note - 69) / 12);
}
const chords = [
  [40, 55, 59, 64, 66],
  [36, 55, 59, 62, 64],
  [33, 52, 55, 59, 64],
  [35, 54, 59, 64, 66],
];
for (const [bar, [bass, ...chord]] of chords.entries()) {
  const at = road + 1.5 * bar;
  const duration = bar === 3 ? 1.37 : 1.74;
  for (const [voice, note] of chord.entries()) {
    const pitch = hz(note);
    sound(
      at,
      duration,
      (t) => {
        const swell = clamp(t * 4.5) * clamp((duration - t) * 3.1);
        const tremolo = 0.68 + 0.32 * Math.sin(tau * 2 * t - 0.93);
        const a = pitch * t + 0.0012 * sine(3.2, t);
        const b = pitch * t * (1.004 + 0.0006 * voice);
        let sum = 0;
        for (let k = 1; k < 10; k++) {
          const cutoff = Math.exp(-k / (2.7 + bar * 0.31 + 1.17 * swell));
          sum += (cutoff * (Math.sin(tau * a * k) + 0.82 * Math.sin(tau * b * k))) / k;
        }
        return 0.027 * swell * tremolo * sum;
      },
      [-0.64, 0.49, -0.26, 0.66][voice],
    );
  }
  for (const [n, offset] of [0, 0.25, 0.5, 0.875, 1, 1.25].entries()) {
    const pitch = hz(bass + (n === 3 || n === 5 ? 12 : 0));
    sound(at + offset, n === 5 ? 0.2 : 0.29, (t) => {
      const level = clamp(t * 116) * Math.exp(-8.8 * t);
      return 0.121 * level * (sine(pitch, t) + 0.31 * sine(2 * pitch, t) + 0.16 * sine(3 * pitch, t));
    });
  }
  // The rear wheel is a damped tom. Its second hit goes to a short, gated space.
  let reflection = 0;
  sound(
    at + 0.5,
    0.37,
    (t) => {
      reflection += 0.34 * (noise() - reflection);
      const room = clamp((0.34 - t) * 32);
      return (
        0.059 *
        room *
        (Math.exp(-22 * t) * Math.sin(tau * (157 * t + 1 - Math.exp(-49 * t))) +
          reflection * (Math.exp(-16 * t) + 0.34 * Math.exp(-4 * t)))
      );
    },
    bar % 2 ? 0.32 : -0.32,
  );
  sound(
    at,
    0.49,
    (t) =>
      0.176 *
      clamp(t * 840) *
      Math.exp(-9.7 * t) *
      Math.sin(tau * (47 * t + 2.5 * (1 - Math.exp(-49 * t)))),
  );
}
// Two echo taps follow each reply. At the crossing, the line inverts.
const lead = [76, 83, 88, 86, 83, 79, 76, 79, 83, 86, 88, 91, 93, 88, 83, 79, 76, 71, 78, 83, 86, 90, 95];
for (const [i, note] of lead.entries()) {
  for (const [delay, gain] of [
    [0, 0.041],
    [0.375, 0.013],
    [0.75, 0.006],
  ]) {
    const at = road + i * 0.25 + delay;
    if (at > road + 5.65) continue;
    const f = hz(note);
    sound(
      at,
      0.51,
      (t) => {
        const sparkle = Math.exp(-13 * t);
        return (
          gain *
          clamp(t * 360) *
          Math.exp(-8 * t) *
          (sine(f, t) +
            0.4 * sine(f * 1.0025, t) +
            sparkle * 0.44 * sine(2 * f, t) +
            0.09 * sparkle * sine(3 * f, t))
        );
      },
      delay === 0 ? -0.38 * Math.cos(i * 0.29) : delay > 0.5 ? -0.74 : 0.74,
    );
  }
}
// Doppler turns at launch, crossover and lift. Short pulses of filtered
// air come off the seven openings as they pass the lens.
for (const [frame, span, pitch] of [
  [42, 0.65, 770],
  [91, 0.96, 668],
  [153, 0.92, 385],
]) {
  let wind = 0;
  sound(
    (start.flight + frame) / fps - span / 2,
    span,
    (t) => {
      const x = t / span;
      const shape = Math.sin(Math.PI * x) ** 3;
      wind += 0.19 * (noise() - wind);
      return shape * (0.046 * wind + 0.021 * Math.sin(tau * pitch * t * (1.18 - 0.22 * x)));
    },
    frame === 91 ? 0.62 : -0.52,
  );
}
for (const frame of [82, 98, 112, 124, 135, 145, 154]) {
  let previous = 0;
  sound((start.flight + frame) / fps, 0.29, (t) => {
    previous += 0.064 * (noise() - previous);
    return 0.073 * previous * Math.sin((Math.PI * t) / 0.29) ** 3;
  });
}
// The dialling pair and the carrier come back from the terminal's small
// speaker as the messages meet at the sun.
const lift = (start.jump - 12) / fps;
const punch = (start.jump + 38) / fps;
const drop = (start.breakout + 6) / fps;
const sweep = punch - lift;
const climb = (t: number, hz: number) => {
  // Integrate an exponential frequency ramp over two octaves.
  const k = Math.log(4) / sweep;
  return Math.sin((tau * hz * Math.expm1(k * t)) / k);
};
sound(lift, sweep, (t) => {
  const u = t / sweep;
  return 0.036 * u * u * (climb(t, 192.5) + 0.78 * climb(t, 334) + 0.41 * climb(t, 450));
});
let muffled = 0,
  air = 0;
sound(lift + 0.29, drop - lift - 0.29, (t) => {
  const progress = (t + 0.29) / (drop - lift);
  const body = clamp((progress - 0.13) / 0.32);
  const source = noise();
  muffled += 0.014 * (source - muffled);
  air += (0.018 + 0.29 * body) * (source - air);
  return (
    body *
    clamp((1 - progress) * 8) *
    (0.047 * air + 0.22 * muffled + 0.014 * sine(60, t)) *
    (0.87 + 0.13 * Math.sin(tau * (2 * t + 1.1 * t * t)))
  );
});
sound(
  punch,
  0.61,
  (t) => 0.12 * Math.exp(-9 * t) * Math.sin(tau * (51 * t + 2.1 * (1 - Math.exp(-28 * t)))),
);
sound(punch, drop - punch, (t) => {
  const u = t / (drop - punch);
  return (
    0.028 *
    clamp(28 * t) *
    clamp((1 - u) * 18) *
    (sine(96.25, t) + sine(97.2, t) + 0.34 * sine(385, t) + 0.19 * sine(668, t))
  );
});
sound(
  drop - 0.09,
  0.19,
  (t) => 0.076 * clamp(t * 42) * Math.exp(-12 * t) * Math.sin(tau * 28 * (1 - Math.exp(-13 * t))),
);
// 171 moving facets, heard as one short strike and a shower of ringing
// overtones. The reply and the wheel pick up the colours of the original keys.
const impact = (start.breakout + 4) / fps;
sound(
  impact,
  0.44,
  (t) =>
    0.135 * Math.exp(-13 * t) * Math.sin(tau * (49 * t + 2.67 * (1 - Math.exp(-37 * t)))) +
    0.103 * noise() * Math.exp(-43 * t),
);
for (let shard = 0; shard < 38; shard++) {
  const onset = 0.032 + Math.pow(0.5 + 0.5 * noise(), 1.8) * 0.57;
  const pitch = 1120 + (0.5 + 0.5 * noise()) * 4900;
  sound(
    impact + onset,
    0.6,
    (t) =>
      0.014 *
      clamp(970 * t) *
      Math.exp(-(9 + shard * 0.4) * t) *
      (sine(pitch, t) + 0.39 * sine(pitch * 1.47, t) + noise() * Math.exp(-92 * t)),
    0.82 * Math.sin(shard * 2.4),
  );
}
for (const [i, note] of [52, 59, 64, 66, 71, 76].entries()) {
  const hz = 440 * 2 ** ((note - 69) / 12);
  sound(
    impact + 0.05 * i,
    5.9,
    (t) =>
      0.018 *
      clamp(3 * t) *
      Math.exp(-0.38 * t) *
      clamp(5.9 - t) *
      (sine(hz, t) + 0.58 * sine(hz * 1.004, t) + 0.22 * sine(2 * hz, t)),
    0.65 * Math.cos(i * 2.4),
  );
}
bell(impact + 1.1, 76, 0.063);
bell(impact + 1.19, 83, 0.055);
bell(impact + 2.86, 88, 0.05);
for (let i = 0; i < 41; i++) {
  sound(
    impact + networkFrames / fps + 3.4 + 0.036 * i + 0.00065 * i * i,
    0.042,
    (t) => 0.024 * (noise() + sine(840, t)) * Math.exp(-145 * t),
  );
}
// The crowd has a quiet rhythm of its own. Use the rising board note,
// vote ticks, private seal and seller's confirmation as the accents.
const through = start.crowd / fps;
let current = 0;
sound(through, 9.75, (t) => {
  current += 0.072 * (noise() - current);
  const wind =
    0.28 + 0.56 * Math.exp(-(((t - 0.47) / 0.33) ** 2)) + 0.69 * Math.exp(-(((t - 8.14) / 0.57) ** 2));
  return wind * clamp(t * 5) * clamp((9.75 - t) * 2) * (0.042 * current + 0.02 * sine(82.4, t));
});
for (const [i, n] of [16, 33, 42, 51, 60, 70, 89, 106, 122, 143, 163, 184, 204, 216].entries()) {
  const hz = [392, 493.88, 587.33, 659.26, 783.99, 987.77, 1318.51][i % 7];
  sound(
    through + n / fps,
    0.23,
    (t) =>
      (0.036 * sine(hz, t) + 0.022 * noise() * Math.exp(-180 * t)) * clamp(t * 700) * Math.exp(-18 * t),
    Math.sin(i * 3.63) * 0.57,
  );
}
key(start.crowd + 120, true);
chime(start.crowd + 84, [668, 770, 1336], 0.046);
chime(start.crowd + 215, [385, 770], 0.055);
for (const [i, note] of [52, 59, 64, 71, 76].entries()) {
  bell(through + 7.26 + i * 0.15, note, 0.036);
}
chime(start.close + 8, [385, 668, 770], 0.042);
chime(start.close + 95, [770, 668, 385], 0.037);

mkdirSync("out", { recursive: true });
const pcm = Buffer.alloc(mix.length * 4);
for (let i = 0; i < mix.length; i++) {
  const fade = clamp((mix.length - i - rate * 0.4) / rate);
  // Feed a few early reflections from the same register. The opposite
  // polarities cancel in a mono downmix, leaving the original dial tone.
  const time = i / rate;
  const spread = clamp((time - road) * 2) * clamp(start.end / fps - 1.1 - time);
  const width =
    spread === 0
      ? 0
      : spread *
        (side[i] + 0.14 * (mix[i - 796] - mix[i - 1266]) + 0.083 * (mix[i - 1982] - mix[i - 2586]));
  const mid = mix[i];
  pcm.writeInt16LE(Math.round(32767 * Math.tanh(1.65 * (mid - width)) * fade), i * 4);
  pcm.writeInt16LE(Math.round(32767 * Math.tanh(1.65 * (mid + width)) * fade), i * 4 + 2);
}
writeFileSync("out/dial.s16le", pcm);
