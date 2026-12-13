import { dialAt, digits, spacing } from "./timeline";

const low = [697, 770, 852, 941];
const high = [1209, 1336, 1477];
const wave = (hz: number, t: number) => Math.sin(2 * Math.PI * hz * t);

export const answerAt = 1.72,
  trainAt = 2.71,
  connectedAt = 3.37;

export function label(time: number) {
  if (time < dialAt) return "DIAL TONE";
  if (time < answerAt) return "DIALING";
  if (time < trainAt) return "ANSWER TONE";
  if (time < connectedAt) return "TRAINING";
  return "CONNECT 14400";
}

// The trace and sound sample this same function. The signal follows
// V.32bis start-up in miniature. It carries no decodable user data.
export function modem(time: number): number {
  function gate(from: number, to: number, signal: number) {
    return signal * Math.max(0, Math.min(1, (time - from) * 200, (to - time) * 200));
  }
  if (time < dialAt) return gate(0.29, 0.76, wave(350, time) + wave(440, time));
  if (time < answerAt) {
    const i = Math.floor((time - dialAt) / spacing);
    if (i >= digits.length) return 0;
    const key = "123456789*0#".indexOf(digits[i]);
    const on = dialAt + i * spacing;
    return gate(on, on + 0.084, wave(low[Math.floor(key / 3)], time) + wave(high[key % 3], time));
  }
  const reversal = (seconds: number) => (Math.floor((time - answerAt) / seconds) % 2 ? -1 : 1);
  if (time < trainAt) {
    return (
      gate(answerAt, 2.36, 1.03 * wave(2100, time) * reversal(0.45)) +
      gate(2.26, 2.66, 0.83 * wave(1800, time) * reversal(0.11)) +
      gate(2.42, trainAt, 0.67 * (wave(600, time) + wave(3000, time)) * reversal(0.09))
    );
  }
  if (time >= connectedAt) return 0;
  // Band-limited pseudo-random quadrature symbols, followed by a second burst.
  const symbol = (seed: number) => {
    const v = Math.sin(seed * 31.3) * 12523;
    return 2 * (v - Math.floor(v)) - 1;
  };
  const n = time * 2400;
  const mix = (1 - Math.cos(Math.PI * (n % 1))) / 2;
  const qam = (phase: number) =>
    symbol(Math.floor(n) + phase) * (1 - mix) + symbol(Math.floor(n) + phase + 1) * mix;
  return gate(
    trainAt,
    connectedAt - 0.025,
    2.55 *
      (qam(0) * wave(1800, time) + qam(311) * wave(1800, time + 0.25 / 1800)) *
      (time > 2.98 && time < 3.04 ? 0.18 : 1) +
      0.21 * wave(600, time),
  );
}
