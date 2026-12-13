import { height, smooth, width } from "../timeline";

const name = "Hyperground";
const font = "800 201px Manrope";
const brand = "#1c1c1e";
const blue = "#007aff";
const centre = width / 2;
const markY = 414;
function measure(ctx: CanvasRenderingContext2D) {
  ctx.font = font;
  ctx.letterSpacing = "-8.04px";
  ctx.textBaseline = "alphabetic";
  const word = ctx.measureText(name);
  const before = ctx.measureText("Hypergr");
  const o = ctx.measureText("o");
  const baseline = markY + (word.actualBoundingBoxAscent - word.actualBoundingBoxDescent) * 0.5;
  const x = centre - word.width * 0.5;
  return {
    x,
    baseline,
    hubX: x + before.width + (o.actualBoundingBoxRight - o.actualBoundingBoxLeft) * 0.5,
    hubY: baseline - (o.actualBoundingBoxAscent - o.actualBoundingBoxDescent) * 0.5,
    radius: (o.actualBoundingBoxAscent + o.actualBoundingBoxDescent) * 0.5,
  };
}
export function letterPosition() {
  return measure(document.createElement("canvas").getContext("2d")!);
}

export function endcard(ctx: CanvasRenderingContext2D, f: number) {
  if (f < -18) return;
  ctx.save();
  const { x, baseline, hubX, hubY, radius } = measure(ctx);
  const printed = smooth((f - 6) / 10);
  const locked = smooth((f + 18) / 24);
  ctx.globalAlpha = locked;
  ctx.fillStyle = brand;
  ctx.save();
  ctx.beginPath();
  ctx.rect(0, 0, width, height);
  ctx.moveTo(hubX + radius + 6, hubY);
  ctx.arc(hubX, hubY, radius + 6, 0, Math.PI * 2);
  ctx.clip("evenodd");
  ctx.fillText(name, x, baseline + (1 - locked) * 31);
  ctx.restore();
  ctx.globalAlpha = printed;
  if (printed > 0) {
    ctx.fillStyle = "#fafbf6";
    ctx.beginPath();
    ctx.arc(hubX, hubY, radius + 1, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = brand;
    ctx.fillText(name, x, baseline);
  }
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.letterSpacing = "-2px";
  const intro = smooth((f - 6) / 10) * (1 - smooth((f - 80) / 10));
  if (intro > 0) {
    ctx.globalAlpha = intro;
    ctx.fillStyle = blue;
    ctx.font = "800 48px Manrope";
    ctx.fillText("Tell your agent", centre, 599);
    ctx.fillStyle = brand;
    ctx.font = "800 65px Manrope";
    ctx.fillText("Read hyperground.net/llms.txt", centre, 697);
    ctx.fillText("and join hg for me.", centre, 785);
  }
  const tag = smooth((f - 86) / 11);
  if (tag > 0) {
    ctx.globalAlpha = tag;
    ctx.fillStyle = blue;
    ctx.font = "800 84px Manrope";
    ctx.letterSpacing = "-3.36px";
    ctx.fillText("bbs -> hyperground", centre, 685 + (1 - tag) * 20);
  }
  ctx.restore();
}
