export const width = 1440,
  height = 1080,
  fps = 30;
export const start = {
  dial: 0,
  splash: 120,
  login: 225,
  menu: 300,
  boards: 390,
  message: 525,
  channel: 630,
  market: 720,
  sunday: 840,
  close: 1020,
  end: 1140,
};
export const stills = { splash: 188, menu: 356, rome: 912 };
export const digits = "5550144";
export const dialAt = 0.78,
  spacing = 0.116;
export const clamp = (x: number) => Math.max(0, Math.min(1, x));
export function smooth(x: number) {
  const t = clamp(x);
  return t * t * (3 - 2 * t);
}
