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
  message: 681,
  channel: 771,
  market: 846,
  sunday: 951,
  jump: 1065,
  breakout: 1147,
  crowd: 1229,
  close: 1335 + networkFrames,
  end: 1470 + networkFrames,
};
// The command appears just before each screen changes. Play the key on that frame.
export const selection = {
  B: start.boards - 13,
  S: start.message - 23,
  C: start.channel - 13,
  M: start.market - 13,
};
export const stills = {
  splash: 290,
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
  rome: start.sunday + 72,
  question: start.boards + 50,
  answer: start.boards + 186,
};
export const digits = "5550144";
export const dialAt = 1.04,
  spacing = 0.116;
export const clamp = (x: number) => Math.max(0, Math.min(1, x));
export function smooth(x: number) {
  const t = clamp(x);
  return t * t * (3 - 2 * t);
}
