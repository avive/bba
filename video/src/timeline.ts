export const width = 1440,
  height = 1080,
  fps = 30;
export const networkFrames = 240;
export const start = {
  dial: 0,
  splash: 195,
  login: 294,
  menu: 366,
  boards: 456,
  attempt: 582,
  rejected: 595,
  expert: 636,
  accepted: 728,
  paid: 752,
  message: 816,
  market: 906,
  sunday: 1011,
  jump: 1125,
  breakout: 1207,
  crowd: 1289,
  close: 1395 + networkFrames,
  end: 1530 + networkFrames,
};
// The command appears just before each screen changes. Play the key on that frame.
export const selection = {
  B: start.boards - 13,
  S: start.message - 23,
  M: start.market - 13,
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
  mosaic: start.jump + 10,
  welcome: start.login + 56,
  menu: start.menu + 81,
  envelope: start.message,
  bicycle: start.market + 70,
  rome: start.sunday + 72,
  wanted: start.boards + 70,
  question: start.boards + 70,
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
