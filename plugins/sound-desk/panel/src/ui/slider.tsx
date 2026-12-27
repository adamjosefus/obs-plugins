import type { Param } from "../desk/protocol.ts";
import { fromUnit, toUnit } from "./scale.ts";

type Props = {
  readonly label: string;
  readonly text: string;
  readonly param: Param;
  readonly value: number;
  readonly onChange: (value: number) => void;
};

const STEPS = 1000;

export const Slider = ({ label, text, param, value, onChange }: Props) => (
  <label className="slider">
    <span>
      {label}
      <output>{text}</output>
    </span>
    <input
      type="range"
      min={0}
      max={STEPS}
      value={Math.round(toUnit(param, value) * STEPS)}
      aria-valuetext={text}
      onChange={(event) => onChange(fromUnit(param, Number(event.target.value) / STEPS))}
    />
  </label>
);
