export type Format = {
  readonly number: (value: number, digits?: number) => string;
  readonly signed: (value: number, digits?: number) => string;
  readonly frequency: (value: number) => string;
};

export const formatFor = (czech: boolean): Format => {
  const number = (value: number, digits = 0) => {
    const text = Math.abs(value).toFixed(digits);
    const sign = value < 0 && Number(text) !== 0 ? "−" : "";
    return sign + (czech ? text.replace(".", ",") : text);
  };
  return {
    number,
    signed: (value, digits = 1) => (Number(value.toFixed(digits)) > 0 ? "+" : "") + number(value, digits),
    frequency: (value) =>
      value < 999.5 ? `${number(value)} Hz` : `${number(value / 1000, value < 9_995 ? 2 : 1)} kHz`,
  };
};
