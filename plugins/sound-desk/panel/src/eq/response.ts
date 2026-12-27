// Gain of the equalizer in dB. Matches the filters in dsp/src/eq.rs, including
// how digital filters squeeze the highest notes.
import type { EqKey } from "../desk/protocol.ts";

export type EqValues = Readonly<Record<EqKey, number>>;
export const LOW_CUT_OFF = 20;
export const HIGH_CUT_OFF = 20_000;

const warp = (frequency: number, rate: number) => Math.tan(Math.PI * Math.min(frequency / rate, 0.49));
const db = (power: number) => 10 * Math.log10(power);

export const bell = (rate: number, center: number, gain: number, q: number) => (frequency: number): number => {
  const x = warp(frequency, rate) / warp(center, rate);
  const a = 10 ** (gain / 40);
  const middle = (1 - x * x) ** 2;
  return db((middle + ((a * x) / q) ** 2) / (middle + (x / (a * q)) ** 2));
};

const lowCut = (rate: number, cut: number) => (frequency: number): number => {
  if (cut <= LOW_CUT_OFF * 1.001) return 0;
  const x4 = (warp(frequency, rate) / warp(cut, rate)) ** 4;
  return db(x4 / (1 + x4));
};

const highCut = (rate: number, cut: number) => (frequency: number): number =>
  cut >= HIGH_CUT_OFF * 0.999 ? 0 : -db(1 + (warp(frequency, rate) / warp(cut, rate)) ** 4);

export const response = (rate: number, v: EqValues) => {
  const parts = [
    lowCut(rate, v.low_cut),
    bell(rate, v.f1, v.g1, v.q1),
    bell(rate, v.f2, v.g2, v.q2),
    bell(rate, v.f3, v.g3, v.q3),
    highCut(rate, v.high_cut),
  ];
  return (frequency: number): number => parts.reduce((sum, part) => sum + part(frequency), 0);
};
