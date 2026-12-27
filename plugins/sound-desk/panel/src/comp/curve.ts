// Output level for an input level, in dB. Matches static_curve in dsp/src/compressor.rs.
import type { CompKey } from "../desk/protocol.ts";

export type CompValues = Readonly<Record<CompKey, number>>;

export const compress = ({ threshold, ratio, knee }: Pick<CompValues, "threshold" | "ratio" | "knee">, input: number) => {
  const over = input - threshold;
  const slope = 1 / ratio - 1;
  if (2 * over <= -knee) return input;
  if (2 * over < knee) return input + (slope * (over + knee / 2) ** 2) / (2 * knee);
  return input + slope * over;
};

/** The ratio that puts a full-scale input at this output level. */
export const ratioFor = (threshold: number, outputAtFullScale: number): number => {
  const rise = outputAtFullScale - threshold;
  return rise <= -threshold / 20 ? 20 : Math.min(20, Math.max(1, -threshold / rise));
};
