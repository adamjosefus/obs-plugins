//! Three bell bands between a low cut and a high cut.

use crate::param::{Param, Scale};
use std::f32::consts::PI;

const LOW_CUT_OFF: f32 = 20.0;
const HIGH_CUT_OFF: f32 = 20_000.0;

pub const EQ: [Param; 11] = [
    Param::log("low_cut", LOW_CUT_OFF, 2_000.0, LOW_CUT_OFF),
    Param::log("high_cut", 200.0, HIGH_CUT_OFF, HIGH_CUT_OFF),
    Param::log("f1", 20.0, 20_000.0, 170.0),
    Param::linear("g1", -18.0, 18.0, 0.0),
    Param::log("q1", 0.3, 8.0, 0.9),
    Param::log("f2", 20.0, 20_000.0, 850.0),
    Param::linear("g2", -18.0, 18.0, 0.0),
    Param::log("q2", 0.3, 8.0, 1.0),
    Param::log("f3", 20.0, 20_000.0, 5_200.0),
    Param::linear("g3", -18.0, 18.0, 0.0),
    Param::log("q3", 0.3, 8.0, 0.8),
];

pub type EqValues = [f32; EQ.len()];

const FILTERS: usize = 5;
const MAX_CHANNELS: usize = 8;
/// Settings glide in steps of this many samples, so dragging does not click.
const STEP: usize = 8;
const GLIDE_SECONDS: f32 = 0.015;
/// How long a cut takes to fade in or out.
const FADE_SECONDS: f32 = 0.03;

/// State-variable filter by A. Simper (Cytomic). Unlike a classic biquad it
/// stays stable and quiet while its settings move.
#[derive(Clone, Copy)]
struct Coefficients {
    a: [f32; 3],
    mix: [f32; 3],
}

#[derive(Clone, Copy, Default)]
struct Memory {
    ic1: f32,
    ic2: f32,
}

impl Coefficients {
    fn new(rate: f32, frequency: f32, k: f32, mix: [f32; 3]) -> Self {
        let g = (PI * (frequency / rate).min(0.49)).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a: [a1, g * a1, g * g * a1], mix }
    }

    fn low_cut(rate: f32, frequency: f32) -> Self {
        let k = std::f32::consts::SQRT_2;
        Self::new(rate, frequency, k, [1.0, -k, -1.0])
    }

    fn high_cut(rate: f32, frequency: f32) -> Self {
        Self::new(rate, frequency, std::f32::consts::SQRT_2, [0.0, 0.0, 1.0])
    }

    fn bell(rate: f32, frequency: f32, gain: f32, q: f32) -> Self {
        let a = 10f32.powf(gain / 40.0);
        let k = 1.0 / (q * a);
        Self::new(rate, frequency, k, [1.0, k * (a * a - 1.0), 0.0])
    }

    /// `share` of the filtered sound in the result, at the start and at the end.
    fn run(&self, memory: &mut Memory, samples: &mut [f32], share: (f32, f32)) {
        let (mut wet, step) = (share.0, (share.1 - share.0) / STEP as f32);
        let [a1, a2, a3] = self.a;
        let [m0, m1, m2] = self.mix;
        let Memory { mut ic1, mut ic2 } = *memory;
        for sample in samples {
            let v0 = *sample;
            let v3 = v0 - ic2;
            let v1 = a1 * ic1 + a2 * v3;
            let v2 = ic2 + a2 * ic1 + a3 * v3;
            ic1 = 2.0 * v1 - ic1;
            ic2 = 2.0 * v2 - ic2;
            wet += step;
            *sample = v0 + wet * (m0 * v0 + m1 * v1 + m2 * v2 - v0);
        }
        // Drop broken input and the endless tiny tail that slows CPUs down.
        let keep = |v: f32| if v.is_finite() && v.abs() > 1e-15 { v } else { 0.0 };
        *memory = Memory { ic1: keep(ic1), ic2: keep(ic2) };
    }
}

pub struct Eq {
    rate: f32,
    glide: f32,
    /// Settings in use right now, on the scale they glide along.
    current: EqValues,
    filters: [Coefficients; FILTERS],
    /// 1 for a filter in use, 0 for a cut that is off, between them while it
    /// fades. Switching at once would click, a cut shifts the phase.
    share: [f32; FILTERS],
    memory: [[Memory; FILTERS]; MAX_CHANNELS],
}

fn to_glide(values: EqValues) -> EqValues {
    std::array::from_fn(|i| if EQ[i].scale == Scale::Log { values[i].ln() } else { values[i] })
}

fn from_glide(values: EqValues) -> EqValues {
    std::array::from_fn(|i| if EQ[i].scale == Scale::Log { values[i].exp() } else { values[i] })
}

/// The share each filter should have. A cut at the end of its range is off.
fn wanted_share(values: EqValues) -> [f32; FILTERS] {
    let [low, high, ..] = values;
    let on = |on: bool| if on { 1.0 } else { 0.0 };
    [on(low > LOW_CUT_OFF * 1.001), 1.0, 1.0, 1.0, on(high < HIGH_CUT_OFF * 0.999)]
}

fn design(rate: f32, values: EqValues) -> [Coefficients; FILTERS] {
    let [low, high, f1, g1, q1, f2, g2, q2, f3, g3, q3] = values;
    [
        Coefficients::low_cut(rate, low),
        Coefficients::bell(rate, f1, g1, q1),
        Coefficients::bell(rate, f2, g2, q2),
        Coefficients::bell(rate, f3, g3, q3),
        Coefficients::high_cut(rate, high),
    ]
}

impl Eq {
    pub fn new(rate: f32, values: EqValues) -> Self {
        Self {
            rate,
            glide: 1.0 - (-(STEP as f32) / (GLIDE_SECONDS * rate)).exp(),
            current: to_glide(values),
            filters: design(rate, values),
            share: wanted_share(values),
            memory: [[Memory::default(); FILTERS]; MAX_CHANNELS],
        }
    }

    pub fn process(&mut self, channels: &mut [&mut [f32]], values: EqValues) {
        let target = to_glide(values);
        let wanted = wanted_share(values);
        let fade = STEP as f32 / (FADE_SECONDS * self.rate);
        let frames = channels.iter().map(|c| c.len()).max().unwrap_or(0);
        for start in (0..frames).step_by(STEP) {
            if self.current != target {
                for (now, goal) in self.current.iter_mut().zip(target) {
                    let next = *now + (goal - *now) * self.glide;
                    *now = if (goal - next).abs() < 1e-4 { goal } else { next };
                }
                self.filters = design(self.rate, from_glide(self.current));
            }
            let before = self.share;
            for (share, goal) in self.share.iter_mut().zip(wanted) {
                *share += (goal - *share).clamp(-fade, fade);
            }
            for (channel, memory) in channels.iter_mut().zip(&mut self.memory) {
                let end = (start + STEP).min(channel.len());
                let Some(samples) = channel.get_mut(start..end) else { continue };
                for (i, (filter, memory)) in self.filters.iter().zip(memory).enumerate() {
                    let share = (before[i], self.share[i]);
                    if share == (0.0, 0.0) {
                        // Old sound must not come back with the next fade in.
                        *memory = Memory::default();
                    } else {
                        filter.run(memory, samples, share);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::param::defaults;

    const RATE: f32 = 48_000.0;

    /// Gain in dB the EQ really applies to a sine.
    fn measure(values: EqValues, frequency: f32) -> f32 {
        let mut eq = Eq::new(RATE, values);
        let mut samples: Vec<f32> =
            (0..96_000).map(|i| (2.0 * std::f64::consts::PI * f64::from(frequency) * f64::from(i) / 48_000.0).sin() as f32).collect();
        eq.process(&mut [&mut samples], values);
        let power = samples[48_000..].iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / 48_000.0;
        (10.0 * (power * 2.0).log10()) as f32
    }

    fn with(changes: &[(usize, f32)]) -> EqValues {
        changes.iter().fold(defaults(&EQ), |mut v, &(i, x)| {
            v[i] = x;
            v
        })
    }

    #[test]
    fn neutral_settings_do_not_touch_the_sound() {
        let mut samples: Vec<f32> = (0..1000).map(|i| ((i * 37 % 101) as f32 - 50.0) / 50.0).collect();
        let original = samples.clone();
        Eq::new(RATE, defaults(&EQ)).process(&mut [&mut samples], defaults(&EQ));
        assert!(samples.iter().zip(&original).all(|(a, b)| (a - b).abs() < 1e-5));
    }

    #[test]
    fn bell_has_its_gain_at_its_frequency() {
        for (frequency, gain) in [(100.0, 6.0), (1_000.0, -12.0), (8_000.0, 18.0)] {
            let measured = measure(with(&[(5, frequency), (6, gain), (7, 1.4)]), frequency);
            assert!((measured - gain).abs() < 0.05, "{frequency} Hz: {measured} dB");
        }
    }

    #[test]
    fn bell_leaves_distant_frequencies_alone() {
        assert!(measure(with(&[(5, 1_000.0), (6, 12.0), (7, 4.0)]), 60.0).abs() < 0.1);
    }

    #[test]
    fn cuts_are_3_db_down_at_their_frequency_and_fall_12_db_per_octave() {
        assert!((measure(with(&[(0, 200.0)]), 200.0) + 3.01).abs() < 0.05);
        assert!((measure(with(&[(0, 400.0)]), 50.0) + 36.1).abs() < 0.3);
        assert!((measure(with(&[(1, 1_000.0)]), 1_000.0) + 3.01).abs() < 0.05);
        assert!((measure(with(&[(1, 500.0)]), 4_000.0) + 36.5).abs() < 0.8);
    }

    #[test]
    fn dragging_a_band_makes_no_clicks() {
        let mut eq = Eq::new(RATE, defaults(&EQ));
        let mut sound: Vec<f32> = (0..48_000).map(|i| (i as f32 * 2.0 * PI * 200.0 / RATE).sin() * 0.25).collect();
        for (i, block) in sound.chunks_mut(1024).enumerate() {
            let jump = if i % 2 == 0 { 18.0 } else { -18.0 };
            eq.process(&mut [block], with(&[(2, 200.0), (3, jump)]));
        }
        // A 200 Hz sine boosted by 18 dB moves at most 0.052 per sample.
        let step = sound.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(step < 0.06, "largest step {step}");
    }

    #[test]
    fn switching_the_cuts_makes_no_clicks() {
        for (cut, off, on) in [(0, LOW_CUT_OFF, 100.0), (0, LOW_CUT_OFF, 1_000.0), (1, HIGH_CUT_OFF, 5_000.0), (1, HIGH_CUT_OFF, 300.0)] {
            let mut eq = Eq::new(RATE, defaults(&EQ));
            let mut sound: Vec<f32> = (0..96_000).map(|i| (i as f32 * 2.0 * PI * 50.0 / RATE).sin() * 0.5).collect();
            for (i, block) in sound.chunks_mut(12_000).enumerate() {
                eq.process(&mut [block], with(&[(cut, if i % 2 == 0 { off } else { on })]));
            }
            // The sine alone moves at most 0.0033 per sample.
            let step = sound.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(step < 0.005, "cut {cut} at {on} Hz: largest step {step}");
        }
    }

    #[test]
    fn recovers_from_broken_input() {
        let values = with(&[(0, 100.0), (3, 6.0)]);
        let mut eq = Eq::new(RATE, values);
        eq.process(&mut [&mut [f32::NAN, f32::INFINITY, 1.0]], values);
        let mut silence = [0.0; 64];
        eq.process(&mut [&mut silence], values);
        assert!(silence.iter().all(|s| s.is_finite()));
    }
}
