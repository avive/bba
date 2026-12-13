// One local mono mix. The modem has the line to itself until CONNECT.
// Key springs, the little answering motif and the pads are synthesized too.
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
for (let i = 0; i < 5; i++) key(start.login + 15 + i * 2.5);
for (let i = 0; i < 9; i++) key(start.close + i * 1.27);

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
for (const [i, note] of [72, 79, 83, 86].entries()) bell(connectedAt + 0.105 * i, note, 0.085);
// Four-beat pulse at 120 bpm. The answering motif returns for
// the closing cadence. An octave below, short bass notes leave air for typing.
const chords = [
  [45, 52, 60, 64, 71],
  [41, 48, 57, 60, 67],
  [48, 55, 59, 62, 67],
  [43, 50, 57, 59, 62],
];
const bars = (start.end - start.splash) / (fps * 2);
for (let bar = 0; bar < bars; bar++) {
  const at = start.splash / fps + bar * 2;
  const chord = chords[bar >= bars - 2 ? 2 : bar % 4];
  for (const note of chord) {
    const hz = 440 * 2 ** ((note - 69) / 12);
    sound(
      at,
      2.55,
      (t) =>
        0.022 *
        clamp(t * 6) *
        clamp((2.55 - t) * 1.25) *
        (sine(hz, t) + 0.56 * sine(hz * 1.004, t) + 0.17 * sine(hz * 2, t)),
    );
  }
  const melody = bar % 2 ? [4, 2, 3, 1, 4, 3, 2, 1] : [2, 3, 4, 1, 2, 4, 3, 1];
  for (let step = 0; step < (bar === bars - 1 ? 2 : 8); step++) {
    const when = at + step * 0.25;
    const note = chord[melody[step]] + 12;
    const accent = step % 4 === 0 ? 0.042 : 0.023;
    bell(when, note, at >= start.sunday / fps ? accent * 0.58 : accent);
    bell(when + 0.375, note, 0.009);
    if (step % 2 === 0) {
      const bass = 440 * 2 ** ((chord[0] - 81) / 12);
      sound(
        when,
        0.37,
        (t) => 0.068 * clamp(t * 100) * Math.exp(-7 * t) * (sine(bass, t) + 0.5 * sine(2 * bass, t)),
      );
      sound(
        when,
        0.25,
        (t) => 0.077 * Math.exp(-21 * t) * Math.sin(tau * (53 * t + 1.8 * (1 - Math.exp(-42 * t)))),
      );
    } else {
      let previous = 0;
      sound(when, 0.086, (t) => {
        const current = noise(),
          high = current - previous;
        previous = current;
        return 0.009 * high * Math.exp(-64 * t);
      });
    }
  }
}
for (const frame of [
  start.boards + 18,
  start.boards + 51,
  start.message + 31,
  start.channel + 18,
  start.market + 36,
]) {
  bell(frame / fps, 76, 0.054);
  bell(frame / fps + 0.08, 81, 0.047);
}

// Envelope and bicycle transitions. The bell has two slightly detuned
// resonances and a much shorter, brighter strike.
for (const frame of [start.message - 16, start.sunday - 10, start.close - 16]) {
  let wind = 0;
  sound(frame / fps, 0.68, (t) => {
    wind += 0.14 * (noise() - wind);
    return 0.065 * wind * Math.sin((Math.PI * t) / 0.68) ** 2;
  });
}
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
for (const [i, note] of [72, 79, 83, 86, 88, 86, 83, 79, 76].entries()) {
  bell(start.sunday / fps + 1 + i * 0.5, note, 0.062);
}
for (const [i, note] of [72, 79, 83, 86, 84].entries()) {
  bell(start.close / fps + i * 0.17, note, 0.068);
}

mkdirSync("out", { recursive: true });
const pcm = Buffer.alloc(mix.length * 2);
for (let i = 0; i < mix.length; i++) {
  const fade = clamp((mix.length - i - rate * 0.4) / rate);
  pcm.writeInt16LE(Math.round(32767 * Math.tanh(1.65 * mix[i]) * fade), i * 2);
}
writeFileSync("out/dial.s16le", pcm);
