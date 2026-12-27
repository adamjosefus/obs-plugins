// What the plugin and the panel tell each other. The Rust side is in server/src/model.rs.
import { Schema } from "effect";

const Param = Schema.Struct({
  value: Schema.Number,
  min: Schema.Number,
  max: Schema.Number,
  log: Schema.Boolean,
});
export type Param = typeof Param.Type;

const filter = <Key extends string>(...keys: ReadonlyArray<Key>) =>
  Schema.NullOr(
    Schema.Struct({ on: Schema.Boolean, params: Schema.Record({ key: Schema.Literal(...keys), value: Param }) }),
  );

const EqFilter = filter("low_cut", "high_cut", "f1", "g1", "q1", "f2", "g2", "q2", "f3", "g3", "q3");
const CompFilter = filter("threshold", "ratio", "knee", "attack", "release", "makeup");

export type EqParams = NonNullable<typeof EqFilter.Type>["params"];
export type CompParams = NonNullable<typeof CompFilter.Type>["params"];
export type EqKey = keyof EqParams;
export type CompKey = keyof CompParams;

export const DeskState = Schema.Struct({
  czech: Schema.Boolean,
  rate: Schema.Number,
  sources: Schema.Array(Schema.Struct({ id: Schema.String, name: Schema.String })),
  source: Schema.String,
  eq: EqFilter,
  comp: CompFilter,
});
export type DeskState = typeof DeskState.Type;

const CompMeters = Schema.Struct({ input: Schema.Number, output: Schema.Number, reduction: Schema.Number });
export type CompMeters = typeof CompMeters.Type;

export const Meters = Schema.Struct({
  spectrum: Schema.NullOr(Schema.Array(Schema.Number)),
  comp: Schema.NullOr(CompMeters),
});
export type Meters = typeof Meters.Type;

export type Kind = "eq" | "comp";
export type Changes = Readonly<Record<string, number>>;
