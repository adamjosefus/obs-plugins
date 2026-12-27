import { useState } from "react";
import type { Changes, EqKey, EqParams } from "../desk/protocol.ts";
import type { Format } from "../ui/format.ts";
import { type Point, path, useGraph } from "../ui/graph.ts";
import { Handle } from "../ui/handle.tsx";
import { clamp, fromUnit, roundTo, toUnit } from "../ui/scale.ts";
import { Slider } from "../ui/slider.tsx";
import type { Text } from "../ui/text.ts";
import { type EqValues, HIGH_CUT_OFF, LOW_CUT_OFF, bell, response } from "./response.ts";

type Props = {
  readonly text: Text;
  readonly format: Format;
  readonly rate: number;
  readonly on: boolean;
  readonly params: EqParams;
  readonly values: EqValues;
  readonly spectrum: ReadonlyArray<number> | null;
  readonly onChange: (changes: Changes) => void;
};

type Band = { readonly id: string; readonly f: EqKey; readonly g?: EqKey; readonly q?: EqKey };
const BANDS = [
  { id: "low", f: "low_cut" },
  { id: "1", f: "f1", g: "g1", q: "q1" },
  { id: "2", f: "f2", g: "g2", q: "q2" },
  { id: "3", f: "f3", g: "g3", q: "q3" },
  { id: "high", f: "high_cut" },
] as const satisfies ReadonlyArray<Band>;
type BandId = (typeof BANDS)[number]["id"];

const HEARING = { min: 20, max: 20_000, log: true };
const LINES = [50, 100, 200, 500, 1000, 2000, 5000, 10_000];
const GAINS = [12, 6, 0, -6, -12];
const MAX_GAIN = 18;
const MARGIN = 14;
const CURVE_POINTS = 240;
/** Quietest level the spectrum shows, in dB. */
const SPECTRUM_FLOOR = -84;
/** Lifts the treble the way mixing desks do, or it would hardly be seen. */
const TILT_PER_OCTAVE = 3;

export const EqPanel = ({ text, format, rate, on, params, values, spectrum, onChange }: Props) => {
  const [selected, setSelected] = useState<BandId>("2");
  const band: Band = BANDS.find(({ id }) => id === selected) ?? BANDS[2];

  const drag = (id: BandId, at: Point) => {
    const target: Band = BANDS.find((b) => b.id === id) ?? BANDS[2];
    const limits = params[target.f];
    const frequency = clamp(fromUnit(HEARING, clamp(at.x / size.width, 0, 1)), limits.min, limits.max);
    const gain = clamp(((middle - at.y) / (middle - MARGIN)) * MAX_GAIN, -MAX_GAIN, MAX_GAIN);
    onChange({ [target.f]: frequency, ...(target.g ? { [target.g]: roundTo(gain, 0.5) } : {}) });
  };
  const resetBand = (id: BandId) => {
    const gain = (BANDS.find((b) => b.id === id) as Band | undefined)?.g;
    if (gain) onChange({ [gain]: 0 });
  };
  const { size, svgProps, grab } = useGraph(drag, resetBand);
  const { width, height } = size;
  const middle = height / 2;
  const x = (frequency: number) => toUnit(HEARING, frequency) * width;
  const y = (gain: number) => middle - (gain / MAX_GAIN) * (middle - MARGIN);

  const curve = (gainAt: (frequency: number) => number): Point[] =>
    Array.from({ length: CURVE_POINTS + 1 }, (_, i) => {
      const unit = i / CURVE_POINTS;
      return { x: unit * width, y: clamp(y(gainAt(fromUnit(HEARING, unit))), -4, height + 4) };
    });

  const spectrumPath = spectrum
    ? `${path(
        spectrum.map((level, i) => {
          const unit = i / (spectrum.length - 1);
          const tilted = level + Math.log2(fromUnit(HEARING, unit) / 1000) * TILT_PER_OCTAVE;
          return { x: unit * width, y: height * (1 - clamp(1 - tilted / SPECTRUM_FLOOR, 0, 1)) };
        }),
      )}L${width} ${height}L0 ${height}Z`
    : "";

  const selectedPath =
    on && band.g && band.q
      ? `${path(curve(bell(rate, values[band.f], values[band.g], values[band.q])))}L${width} ${y(0)}L0 ${y(0)}Z`
      : "";

  const label = ({ id }: Band) => (id === "low" ? text.low : id === "high" ? text.high : `${text.band} ${id}`);
  const isOff = ({ f }: Band) =>
    (f === "low_cut" && values[f] <= LOW_CUT_OFF * 1.001) || (f === "high_cut" && values[f] >= HIGH_CUT_OFF * 0.999);

  const slider = (key: EqKey, name: string, shown: string, step?: number) => (
    <Slider
      key={key}
      label={name}
      text={shown}
      param={params[key]}
      value={values[key]}
      onChange={(value) => onChange({ [key]: step ? roundTo(value, step) : value })}
    />
  );

  return (
    <div className="eq">
      <svg {...svgProps} role="img" aria-label={text.eqGraph} className="graph">
        {LINES.map((f) => (
          <line key={f} className="grid" x1={x(f)} x2={x(f)} y1={0} y2={height} />
        ))}
        {GAINS.map((g) => (
          <g key={g}>
            <line className={g === 0 ? "grid zero" : "grid"} x1={0} x2={width} y1={y(g)} y2={y(g)} />
            <text className="tick" x={6} y={y(g) - 5}>
              {g === 0 ? "0 dB" : format.signed(g, 0)}
            </text>
          </g>
        ))}
        <path className="spectrum" d={spectrumPath} />
        {LINES.map((f) => (
          <text key={f} className="tick" x={x(f) + 5} y={height - 8}>
            {f < 1000 ? f : `${f / 1000}k`}
          </text>
        ))}
        <path className="selection" d={selectedPath} />
        <path className={on ? "curve" : "curve off"} d={path(curve(on ? response(rate, values) : () => 0))} />
        {BANDS.map((b: Band & { readonly id: BandId }) => (
          <Handle
            key={b.id}
            at={{ x: clamp(x(values[b.f]), MARGIN, width - MARGIN), y: y(b.g ? values[b.g] : isOff(b) ? 0 : -3) }}
            mark={b.id === "low" ? text.handles.low : b.id === "high" ? text.handles.high : b.id}
            active={b.id === selected}
            cursor={b.g ? "grab" : "ew-resize"}
            onGrab={(event) => {
              setSelected(b.id);
              grab(b.id)(event);
            }}
          />
        ))}
      </svg>
      <div className="bands">
        {BANDS.map((b: Band & { readonly id: BandId }) => (
          <button key={b.id} type="button" aria-pressed={b.id === selected} onClick={() => setSelected(b.id)}>
            <span>{label(b)}</span>
            <span>{isOff(b) ? text.off : format.frequency(values[b.f])}</span>
          </button>
        ))}
      </div>
      <div className="sliders">
        {slider(band.f, text.frequency, isOff(band) ? text.off : format.frequency(values[band.f]))}
        {band.g && slider(band.g, text.gain, `${format.signed(values[band.g])} dB`, 0.5)}
        {band.q && slider(band.q, text.width, format.number(values[band.q], 2))}
      </div>
    </div>
  );
};
