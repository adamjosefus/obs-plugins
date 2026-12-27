import type { PointerEvent } from "react";
import type { Point } from "./graph.ts";

type Props = {
  readonly at: Point;
  readonly mark: string;
  readonly active: boolean;
  readonly cursor: string;
  readonly onGrab: (event: PointerEvent<SVGElement>) => void;
};

/** The visible dot is small, the area that reacts to a finger is not. */
export const Handle = ({ at, mark, active, cursor, onGrab }: Props) => (
  <g
    className={active ? "handle active" : "handle"}
    transform={`translate(${at.x.toFixed(1)} ${at.y.toFixed(1)})`}
    style={{ cursor }}
    onPointerDown={onGrab}
  >
    <circle r={24} className="reach" />
    <circle r={12} />
    <text y={4.5}>{mark}</text>
  </g>
);
