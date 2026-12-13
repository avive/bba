// One local mono mix. The modem has the line to itself until CONNECT.
// A pitched phrase grows out of the dialled number. No backing track.
import { mkdirSync, writeFileSync } from "node:fs";
import { modem, connectedAt } from "../src/modem.ts";
import { fps, start, clamp } from "../src/timeline.ts";

const rate = 48000;
const mix = new Float32Array((start.end * rate) / fps);
const tau = 2 * Math.PI;
const sine = (hz: number, t: number) => Math.sin(tau * hz * t);
let seed = 14400;
function noise() {
  seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
  return seed / 2147483648 - 1;
}
function sound(at: number, seconds: number, fn: (time: number) => number) {
  const offset = Math.round(at * rate);
  for (let i = 0; i < Math.round(seconds * rate) && offset + i < mix.length; i++)
    mix[offset + i] += fn(i / rate) * clamp((seconds - i / rate) * 120);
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
for (const cut of [
  start.splash,
  start.login,
  start.menu,
  start.boards,
  start.message,
  start.channel,
  start.market,
  start.close,
])
  key(cut - 1, true);
for (let i = 0; i < 5; i++) key(start.login + 8 + i * 3.2);
for (let i = 0; i < 18; i++) key(start.close + 54 + i);
for (let i = 0; i < 12; i++) key(start.market + i * 1.25);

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
chime(start.login + 26, [668, 770], 0.055);
chime(start.boards + 99, [770, 668], 0.061);
chime(start.boards + 157, [385], 0.055);
chime(start.boards + 177, [385, 668, 770, 1336], 0.043);
chime(start.message + 11, [770, 668], 0.052);
chime(start.market + 36, [385, 770], 0.055);
for (const frame of [
  start.splash + 10,
  start.menu + 1,
  start.menu + 4,
  start.menu + 7,
  start.channel + 18,
]) {
  sound(frame / fps, 0.07, (t) => 0.032 * (sine(480, t) + noise()) * Math.exp(-55 * t));
}

// A folded envelope closes with a dry click.
key(start.message - 5, true);
key(start.message + 8);
let rumble = 0;
sound(start.sunday / fps - 0.2, 6.15, (t) => {
  rumble += 0.046 * (noise() - rumble);
  return 0.092 * rumble * clamp(t * 2) * clamp((6.15 - t) * 2);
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
for (let i = 0; i < 94; i++) {
  sound(start.sunday / fps + 0.24 + i * 0.058, 0.023, (t) => 0.023 * noise() * Math.exp(-224 * t));
}
// Carry the bell overtone into a short resolving phrase.
for (const [i, note] of [76, 83, 88, 86, 83, 79].entries())
  bell(start.sunday / fps + 1.0 + i * 0.62, note, 0.046);
chime(start.close + 72, [1336, 770, 668, 385], 0.045);

mkdirSync("out", { recursive: true });
const pcm = Buffer.alloc(mix.length * 2);
for (let i = 0; i < mix.length; i++) {
  const fade = clamp((mix.length - i - rate * 0.4) / rate);
  pcm.writeInt16LE(Math.round(32767 * Math.tanh(1.65 * mix[i]) * fade), i * 2);
}
writeFileSync("out/dial.s16le", pcm);
