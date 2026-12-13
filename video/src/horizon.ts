export const ridge = (x: number) =>
  Math.round(
    (0.52 +
      0.24 * Math.cos(x * 0.103) +
      0.13 * Math.sin(x * 0.21) +
      0.065 * Math.cos(x * 0.39) +
      0.03 * Math.sin(x * 1.7)) *
      (15 + Math.abs(x - 180) * 0.31),
  );
