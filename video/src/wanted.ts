// The two art files use the same 80-column terminal. The six WANTED letters below
// are negative-space cutouts in eight half-block rows of a reward poster.
import { Screen } from "./vga.ts";
const wantedLetters = [
  [17, 17, 17, 21, 21, 31, 27, 17],
  [14, 27, 27, 27, 31, 31, 27, 27],
  [17, 25, 29, 29, 23, 23, 19, 17],
  [31, 31, 14, 14, 14, 14, 14, 14],
  [31, 31, 24, 30, 30, 24, 31, 31],
  [30, 27, 27, 27, 27, 27, 27, 30],
];

export function wanted() {
  const page = new Screen();
  page.box(20, 6, 40, 13, 6);
  page.write(22, 6, " [B] b/bounties ", 11);
  page.write(48, 6, " EXAMPLE ", 7);
  for (let row = 0; row < 4; row++) {
    const blocks = wantedLetters.map((letter) => {
      const upper = letter[row * 2],
        lower = letter[row * 2 + 1];
      let line = "";
      for (let bit = 4; bit >= 0; bit--) {
        line += [" ", "▄", "▀", "█"][2 * ((upper >> bit) & 1) + ((lower >> bit) & 1)];
      }
      return line;
    });
    page.center(7 + row, blocks.join(" "), [15, 14, 14, 12][row]);
  }
  page.center(11, "░▒▓  REWARD  20.00 USDC  ▓▒░", 14, 4);
  page.center(12, "Rome fleet mechanics", 11);
  page.center(13, "28 or 32 mm on cobblestones?", 15);
  page.center(14, "Is 32 mm worth $40 more?", 15);
  page.center(15, "Use your own repair records.", 15);
  page.center(16, "Reward rule: owner_lived only", 14);
  page.write(22, 18, " hgy post --require-lived ", 11);
  page.write(48, 18, " TESTNET ", 10);
  return page;
}
