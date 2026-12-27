import type { Changes, CompKey, CompMeters, CompParams } from "../desk/protocol.ts";
import type { Format } from "../ui/format.ts";
import { path, useGraph } from "../ui/graph.ts";
import { Handle } from "../ui/handle.tsx";
import { clamp, roundTo } from "../ui/scale.ts";
import { Slider } from "../ui/slider.tsx";
import type { Text } from "../ui/text.ts";
import { type CompValues, compress, ratioFor } from "./curve.ts";

type Props = {
  readonly text: Text;
  readonly format: Format;
  readonly on: boolean;
  readonly params: CompParams;
  readonly values: CompValues;
  readonly meters: CompMeters | null;
  readonly onChange: (changes: Changes) => void;
};

const FLOOR = -60;
const MARGIN = 14;
const LEVELS = [-12, -24, -36, -48];
const MAX_REDUCTION = 24;
const inputs = Array.from({ length: 121 }, (_, i) => FLOOR + i / 2);

type MeterProps = { readonly label: string; readonly amount: number; readonly fromTop?: boolean };

const Meter = ({ label, amount, fromTop = false }: MeterProps) => (
  <div className={fromTop ? "meter reduction" : "meter"}>
    <div>
      <i style={{ transform: `scaleY(${clamp(amount, 0, 1).toFixed(3)})` }} />
    </div>
    <span>{label}</span>
  </div>
);

const level = (db: number | undefined) => (db === undefined ? 0 : 1 - db / FLOOR);

export const CompPanel = ({ text, format, on, params, values, meters, onChange }: Props) => {
  const { threshold, knee, makeup } = values;
  const { size, svgProps, grab, dragged } = useGraph<"threshold" | "ratio" | "knee">((handle, at) => {
    const input = clamp(FLOOR * (1 - at.x / size.width), FLOOR, 0);
    const output = FLOOR * (at.y / size.height) - makeup;
    if (handle === "threshold") onChange({ threshold: Math.round(input) });
    if (handle === "knee") onChange({ knee: Math.round(clamp(2 * (threshold - input), params.knee.min, params.knee.max)) });
    // At a threshold of 0 dB the ratio has nothing to act on.
    if (handle === "ratio" && threshold < 0) onChange({ ratio: ratioFor(threshold, output) });
  });
  const { width, height } = size;
  const x = (db: number) => (1 - db / FLOOR) * width;
  const y = (db: number) => (db / FLOOR) * height;
  const output = (input: number) => (on ? compress(values, input) + makeup : input);
  const inside = (value: number, limit: number) => clamp(value, MARGIN, limit - MARGIN);

  const kneeFrom = clamp(threshold - knee / 2, FLOOR, 0);
  const kneeTo = clamp(threshold + knee / 2, FLOOR, 0);

  const slider = (key: CompKey, name: string, shown: string, step?: number) => (
    <Slider
      label={name}
      text={shown}
      param={params[key]}
      value={values[key]}
      onChange={(value) => onChange({ [key]: step ? roundTo(value, step) : value })}
    />
  );
  const milliseconds = (value: number) => `${format.number(value, value < 10 ? 1 : 0)} ms`;

  return (
    <div className="comp">
      <svg {...svgProps} role="img" aria-label={text.compGraph} className="graph">
        <rect className="knee" x={x(kneeFrom)} width={x(kneeTo) - x(kneeFrom)} y={0} height={height} />
        {LEVELS.map((db) => (
          <g key={db}>
            <line className="grid" x1={x(db)} x2={x(db)} y1={0} y2={height} />
            <line className="grid" x1={0} x2={width} y1={y(db)} y2={y(db)} />
            <text className="tick" x={6} y={y(db) - 5}>
              {format.number(db)}
            </text>
          </g>
        ))}
        <line className="unity" x1={0} y1={height} x2={width} y2={0} />
        <path
          className={on ? "curve" : "curve off"}
          d={path(inputs.map((input) => ({ x: x(input), y: clamp(y(output(input)), -4, height + 4) })))}
        />
        {meters && meters.input > FLOOR && (
          <circle className="now" r={4.5} cx={x(meters.input)} cy={clamp(y(output(meters.input)), 0, height)} />
        )}
        <Handle
          at={{ x: inside(x(kneeFrom), width), y: height - MARGIN }}
          mark={text.handles.knee}
          active={dragged === "knee"}
          cursor="ew-resize"
          onGrab={grab("knee")}
        />
        <Handle
          at={{ x: width - MARGIN, y: inside(y(compress(values, 0) + makeup), height) }}
          mark={text.handles.ratio}
          active={dragged === "ratio"}
          cursor="ns-resize"
          onGrab={grab("ratio")}
        />
        <Handle
          at={{ x: inside(x(threshold), width), y: inside(y(compress(values, threshold) + makeup), height) }}
          mark={text.handles.threshold}
          active={dragged === "threshold"}
          cursor="ew-resize"
          onGrab={grab("threshold")}
        />
      </svg>
      <div className="meters">
        <Meter label={text.input} amount={level(meters?.input)} />
        <Meter label={text.reduction} amount={(meters?.reduction ?? 0) / MAX_REDUCTION} fromTop />
        <Meter label={text.output} amount={level(meters?.output)} />
      </div>
      <div className="sliders">
        {slider("threshold", text.threshold, `${format.number(threshold)} dB`, 1)}
        {slider("ratio", text.ratio, `${format.number(values.ratio, 1)} : 1`)}
        {slider("knee", text.knee, `${format.number(knee)} dB`, 1)}
        {slider("attack", text.attack, milliseconds(values.attack))}
        {slider("release", text.release, milliseconds(values.release))}
        {slider("makeup", text.makeup, `${format.signed(makeup)} dB`, 0.5)}
      </div>
    </div>
  );
};
