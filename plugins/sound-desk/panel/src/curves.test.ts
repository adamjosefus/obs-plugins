import { expect, test } from "bun:test";
import { compress, ratioFor } from "./comp/curve.ts";
import { response } from "./eq/response.ts";

const flat = { low_cut: 20, high_cut: 20_000, f1: 170, g1: 0, q1: 1, f2: 850, g2: 0, q2: 1, f3: 5200, g3: 0, q3: 1 };

// The same numbers as in dsp/src/eq.rs: the drawn curve is the one you hear.
test("the drawn EQ curve matches the sound", () => {
  expect(response(48_000, flat)(1000)).toBeCloseTo(0, 6);
  expect(response(48_000, { ...flat, f2: 8000, g2: 18, q2: 1.4 })(8000)).toBeCloseTo(18, 6);
  expect(response(48_000, { ...flat, low_cut: 200 })(200)).toBeCloseTo(-3.01, 2);
  expect(response(48_000, { ...flat, high_cut: 500 })(4000)).toBeCloseTo(-36.5, 0);
});

test("dragging the ratio handle is the inverse of the curve", () => {
  for (const ratio of [1, 1.5, 4, 19]) {
    const values = { threshold: -30, ratio, knee: 0 };
    expect(ratioFor(-30, compress(values, 0))).toBeCloseTo(ratio, 6);
  }
  expect(ratioFor(-30, -40)).toBe(20);
});
