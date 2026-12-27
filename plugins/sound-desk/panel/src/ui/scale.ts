import type { Param } from "../desk/protocol.ts";

export const clamp = (value: number, min: number, max: number): number => Math.min(max, Math.max(min, value));

/** Position of a value between its limits, 0 to 1. */
export const toUnit = ({ min, max, log }: Omit<Param, "value">, value: number): number =>
  clamp(log ? Math.log(value / min) / Math.log(max / min) : (value - min) / (max - min), 0, 1);

export const fromUnit = ({ min, max, log }: Omit<Param, "value">, unit: number): number =>
  log ? min * (max / min) ** unit : min + unit * (max - min);

export const roundTo = (value: number, step: number): number => Math.round(value / step) * step;
