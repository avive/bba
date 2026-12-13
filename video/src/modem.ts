// V.32bis §§4–6. Synthesize the line from a known successful negotiation.
// Times are edited, especially ringback and the answer tone. Carrier rates,
// scrambler taps, symbol timing and the minimum training lengths stay intact.
import { dataRate, dialAt, digits, spacing } from "./timeline.ts";
const low = [697, 770, 852, 941],
  high = [1209, 1336, 1477];
const wave = (hz: number, t: number) => Math.sin(2 * Math.PI * hz * t);
const baud = 2400;
export const answerAt = 2.24,
  trainAt = 3.5;
const ringAt = 1.92;

function conditioning(caller: boolean, rateBits: string, repeats: number, final: boolean) {
  const symbols: number[] = [];
  const quadrant = [0, 1, 3, 2];
  for (let i = 0; i < 256; i++) symbols.push(i % 2);
  for (let i = 0; i < 16; i++) symbols.push(2 + (i % 2));
  let history = 0;
  function scramble(bit: number) {
    const output = (bit ^ (history >> (caller ? 17 : 4)) ^ (history >> 22)) & 1;
    history = ((history << 1) | output) & 0x7fffff;
    return output;
  }
  for (let i = 0; i < 1280; i++) {
    const first = scramble(1),
      second = scramble(1);
    symbols.push(i < 256 ? 2 * first : quadrant[2 * first + second]);
  }
  // Table 2. Differential rotation in quarter-turns, starting on the last
  // TRN symbol. Table 6 ends R2/R3 with the 14,400 bit/s selection.
  const bits = rateBits.repeat(repeats) + (final ? "1111100110011001" : "");
  for (let i = 0; i < bits.length; i += 2) {
    const pair = 2 * scramble(Number(bits[i])) + scramble(Number(bits[i + 1]));
    symbols.push((symbols[symbols.length - 1] + [1, 0, 2, 3][pair]) % 4);
  }
  return symbols;
}

const allRates = "0000111111111001",
  selected = "0000100110011001";
const answer = conditioning(false, allRates, 20, false);
const call = conditioning(true, allRates, 228, true);
const confirm = conditioning(false, selected, 16, true);
const second = trainAt + answer.length / baud;
const third = second + (256 + 16 + 1280 + 16 * 8) / baud;
export const connectedAt = third + (confirm.length + 128) / baud;
export function label(time: number) {
  if (time < dialAt) return "DIAL TONE";
  if (time < ringAt) return "DIALING";
  if (time < answerAt) return "RINGING";
  if (time < 3.3) return "ANSWER TONE";
  if (time < connectedAt) return "TRAINING";
  return "CONNECT " + dataRate;
}

// Raised-cosine interpolation across neighbouring symbols. Sample from the
// absolute clock, so the scope can seek to the same instant as the soundtrack.
function carrier(symbols: number[], t: number) {
  const n = t * baud;
  if (n < 0 || n >= symbols.length) return 0;
  const phase = 2 * Math.PI * 1800 * t;
  const i = Math.floor(n);
  let a = 0,
    b = 0;
  for (let j = Math.max(i - 4, 0); j <= Math.min(i + 4, symbols.length - 1); j++) {
    const x = n - j;
    const sinc = Math.abs(x) < 1e-7 ? 1 : Math.sin(Math.PI * x) / (Math.PI * x);
    const weight =
      sinc *
      (Math.abs(Math.abs(x) - 2) < 1e-7 ? Math.PI / 4 : Math.cos((Math.PI * x) / 4) / (1 - (x * x) / 4));
    const state = symbols[j];
    if (state % 2 === 0) a += state === 0 ? weight : -weight;
    else b += state === 1 ? weight : -weight;
  }
  return a * Math.sin(phase) + b * Math.cos(phase);
}
export function modem(time: number) {
  function gate(from: number, to: number, signal: number) {
    return signal * Math.max(0, Math.min(1, (time - from) * 250, (to - time) * 250));
  }
  if (time < dialAt) return gate(0.73, 1.01, wave(350, time) + wave(440, time));
  if (time < ringAt) {
    const i = Math.floor((time - dialAt) / spacing);
    if (i >= digits.length) return 0;
    const key = "123456789*0#".indexOf(digits[i]);
    const on = dialAt + i * spacing;
    return gate(on, on + 0.074, wave(low[Math.floor(key / 3)], time) + wave(high[key % 3], time));
  }
  if (time < answerAt) return gate(ringAt, 2.17, 0.55 * (wave(440, time) + wave(480, time)));
  if (time < trainAt) {
    const reversal = Math.floor((time - answerAt) / 0.45) % 2 ? -1 : 1;
    const ac = 3.31,
      ca = ac + 160 / baud,
      cc = ca + 64 / baud,
      again = cc + 64 / baud;
    return (
      gate(answerAt, ac, 0.97 * wave(2100, time) * reversal) +
      gate(3.25, again + 0.009, 0.84 * wave(1800, time) * (time < cc ? 1 : -1)) +
      gate(
        ac,
        trainAt - 16 / baud,
        0.64 * (wave(600, time) + wave(3000, time)) * (time >= ca && time < again ? -1 : 1),
      )
    );
  }
  if (time >= connectedAt) return 0;
  return carrier(answer, time - trainAt) + carrier(call, time - second) + carrier(confirm, time - third);
}
