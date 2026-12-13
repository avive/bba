export const width = 1440,
  height = 1080,
  fps = 30;
export const start = {
  dial: 0,
  splash: 195,
  login: 345,
  menu: 420,
  boards: 510,
  message: 735,
  channel: 840,
  market: 930,
  sunday: 1050,
  jump: 1230,
  close: 1350,
  end: 1470,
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
  jump: 1304,
  mosaic: 1240,
  welcome: 401,
  menu: 501,
  rome: 1122,
  question: 560,
  answer: 696,
};
export const digits = "5550144";
export const dialAt = 1.04,
  spacing = 0.116;
export const clamp = (x: number) => Math.max(0, Math.min(1, x));
export function smooth(x: number) {
  const t = clamp(x);
  return t * t * (3 - 2 * t);
}
