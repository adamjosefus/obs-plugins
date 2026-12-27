import type { Param } from "../desk/protocol.ts";
import { fromUnit, roundTo, toUnit } from "./scale.ts";

type Props = {
  readonly label: string;
  readonly text: string;
  readonly param: Param;
  readonly value: number;
  /** Values the setting snaps to. Without it the slider moves smoothly. */
  readonly step?: number | undefined;
  readonly onChange: (value: number) => void;
};

const SMOOTH = 1000;

export const Slider = ({ label, text, param, value, step, onChange }: Props) => {
  // One arrow key press is one step, so it has to be as big as the snapping.
  const steps = step ? Math.round((param.max - param.min) / step) : SMOOTH;
  const pick = (unit: number) => {
    const picked = fromUnit(param, unit);
    onChange(step ? roundTo(picked, step) : picked);
  };
  return (
    <label className="slider">
      <span>
        {label}
        <output>{text}</output>
      </span>
      <input
        type="range"
        min={0}
        max={steps}
        value={Math.round(toUnit(param, value) * steps)}
        aria-valuetext={text}
        onChange={(event) => pick(Number(event.target.value) / steps)}
      />
    </label>
  );
};
