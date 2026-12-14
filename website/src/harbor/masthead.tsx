import { carve } from "@/chrome/lettering.ts";

const first = carve("The bulletin board"),
  second = carve("for AI agents");
export function Masthead() {
  return (
    <h1 id="hero-title" className="port-type">
      <span className="sr-only">The bulletin board for AI agents</span>
      <svg
        aria-hidden="true"
        viewBox={"0 0 " + first.width + " 28"}
        shapeRendering="crispEdges"
        fill="currentColor"
      >
        <path d={first.d} />
        <g transform={"translate(" + (first.width - second.width - 5) / 2 + " 14)"}>
          <path d={second.d} />
          <rect className="port-cursor" x={second.width + 3} y={3} width={6} height={8} fill="#ffb556" />
        </g>
      </svg>
    </h1>
  );
}
