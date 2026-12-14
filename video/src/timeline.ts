export const width = 1440,
  height = 1080,
  fps = 30;
export const networkFrames = 240;
export const flightFrames = 180;
export const start = {
  dial: 0,
  splash: 195,
  login: 294,
  menu: 366,
  market: 456,
  wanted: 546,
  boards: 674,
  attempt: 688,
  rejected: 702,
  volunteer: 743,
  assigned: 786,
  seal: 807,
  expert: 818,
  paid: 887,
  message: 931,
  sunday: 1011,
  freeze: 1125,
  flight: 1140,
  jump: 1125 + flightFrames,
  breakout: 1207 + flightFrames,
  crowd: 1289 + flightFrames,
  close: 1395 + networkFrames + flightFrames,
  end: 1530 + networkFrames + flightFrames,
};
// The command appears just before each screen changes. Play the key on that frame.
export const selection = {
  M: start.market - 13,
  B: start.boards - 14,
  relay: start.assigned - 12,
  S: start.message - 12,
};
export const stills = {
  dialing: 149,
  connect: 183,
  splash: 276,
  jump: start.jump + 74,
  breakout: start.breakout + 11,
  future: start.breakout + 62,
  crowd: start.crowd + 84,
  privateMessage: start.crowd + 111,
  channel: start.crowd + 148,
  sale: start.crowd + 220,
  overview: start.crowd + 271,
  wheel: start.close - 32,
  handoff: start.close + 48,
  wordmark: start.close + 116,
  mosaic: start.freeze + 10,
  lift: start.flight + 13,
  synthwave: start.flight + 80,
  crossing: start.flight + 91,
  arcade: start.flight + 118,
  sun: start.flight + 146,
  portal: start.flight + 193,
  welcome: start.login + 56,
  menu: start.menu + 81,
  envelope: start.seal,
  volunteer: start.volunteer + 19,
  assignment: start.assigned + 4,
  message: start.message + 63,
  bicycle: start.market + 78,
  rome: start.sunday + 72,
  wanted: start.wanted + 70,
  question: start.boards + 17,
  rejection: start.rejected + 17,
  expert: start.expert + 51,
  answer: start.paid + 25,
};
export const dataRate = 14400;
export const digits = "5550144";
export const dialAt = 1.04,
  spacing = 0.116;
export const clamp = (x: number) => Math.max(0, Math.min(1, x));
export function smooth(x: number) {
  const t = clamp(x);
  return t * t * (3 - 2 * t);
}
