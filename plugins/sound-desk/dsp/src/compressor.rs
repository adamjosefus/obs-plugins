//! Compressor with a soft knee. All channels share one gain, so the stereo
//! picture does not wander.

use crate::param::Param;

pub const COMP: [Param; 6] = [
    Param::linear("threshold", -60.0, 0.0, -18.0),
    Param::log("ratio", 1.0, 20.0, 3.0),
    Param::linear("knee", 0.0, 30.0, 6.0),
    Param::log("attack", 0.5, 200.0, 10.0),
    Param::log("release", 20.0, 2_000.0, 150.0),
    Param::linear("makeup", 0.0, 24.0, 0.0),
];

pub type CompValues = [f32; COMP.len()];

const SILENCE: f32 = -120.0;
/// Meters stop here, so one broken sample cannot hold them up for long.
const LOUDEST: f32 = 24.0;

/// Output level for an input level, both in dB, without makeup gain.
pub fn static_curve(threshold: f32, ratio: f32, knee: f32, input: f32) -> f32 {
    let over = input - threshold;
    let slope = 1.0 / ratio - 1.0;
    if 2.0 * over <= -knee {
        input
    } else if 2.0 * over < knee {
        input + slope * (over + knee / 2.0).powi(2) / (2.0 * knee)
    } else {
        input + slope * over
    }
}

/// Loudest moment of a block, in dB. `reduction` is positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompMeters {
    pub input: f32,
    pub output: f32,
    pub reduction: f32,
}

fn to_db(amplitude: f32) -> f32 {
    if amplitude > 1e-6 { 20.0 * amplitude.log10() } else { SILENCE }
}

pub struct Compressor {
    rate: f32,
    released: f32,
    reduction: f32,
    makeup: f32,
}

impl Compressor {
    pub fn new(rate: f32, values: CompValues) -> Self {
        Self { rate, released: 0.0, reduction: 0.0, makeup: values[5] }
    }

    pub fn process(&mut self, channels: &mut [&mut [f32]], values: CompValues) -> CompMeters {
        let [threshold, ratio, knee, attack, release, makeup] = values;
        let keep = |milliseconds: f32| (-1000.0 / (milliseconds * self.rate)).exp();
        let (attack, release, glide) = (keep(attack), keep(release), keep(10.0));
        let frames = channels.iter().map(|c| c.len()).max().unwrap_or(0);
        let (mut loudest_in, mut loudest_out, mut most) = (0f32, 0f32, 0f32);

        for i in 0..frames {
            let peak = channels.iter().filter_map(|c| c.get(i)).fold(0f32, |peak, s| peak.max(s.abs()));
            let level = to_db(peak);
            let wanted = level - static_curve(threshold, ratio, knee, level);
            // Release first, attack second: the gain follows the envelope, not
            // every wave, so low voices do not distort.
            self.released = wanted.max(release * self.released + (1.0 - release) * wanted);
            self.reduction = attack * self.reduction + (1.0 - attack) * self.released;
            self.makeup = glide * self.makeup + (1.0 - glide) * makeup;
            let gain = 10f32.powf((self.makeup - self.reduction) / 20.0);
            for channel in channels.iter_mut() {
                if let Some(sample) = channel.get_mut(i) {
                    *sample *= gain;
                }
            }
            loudest_in = loudest_in.max(peak);
            loudest_out = loudest_out.max(peak * gain);
            most = most.max(self.reduction);
        }
        if !(self.released.is_finite() && self.reduction.is_finite()) {
            (self.released, self.reduction) = (0.0, 0.0);
        }
        // Endless tiny tails slow CPUs down.
        let keep = |v: f32| if v > 1e-6 { v } else { 0.0 };
        (self.released, self.reduction) = (keep(self.released), keep(self.reduction));
        CompMeters { input: to_db(loudest_in).min(LOUDEST), output: to_db(loudest_out).min(LOUDEST), reduction: most }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::param::defaults;

    fn steady_output(values: CompValues, input_db: f32) -> f32 {
        let mut sound = vec![10f32.powf(input_db / 20.0); 48_000 * 3];
        Compressor::new(48_000.0, values).process(&mut [&mut sound], values);
        to_db(*sound.last().unwrap())
    }

    #[test]
    fn follows_the_drawn_curve() {
        for knee in [0.0, 12.0, 30.0] {
            for input in [-50.0, -30.0, -24.0, -18.0, -6.0, 0.0] {
                let expected = static_curve(-24.0, 4.0, knee, input) + 5.0;
                let measured = steady_output([-24.0, 4.0, knee, 5.0, 100.0, 5.0], input);
                assert!((measured - expected).abs() < 0.05, "knee {knee}, {input} dB: {measured} vs {expected}");
            }
        }
    }

    #[test]
    fn curve_is_smooth_and_never_falls() {
        let curve = |x: f32| static_curve(-24.0, 20.0, 12.0, x);
        for i in -600..0 {
            let step = curve((i + 1) as f32 / 10.0) - curve(i as f32 / 10.0);
            assert!((0.0..=0.1001).contains(&step));
        }
    }

    #[test]
    fn ratio_one_changes_nothing() {
        assert!((steady_output([-40.0, 1.0, 6.0, 5.0, 100.0, 0.0], -3.0) + 3.0).abs() < 0.01);
    }

    #[test]
    fn attack_and_release_take_the_time_they_promise() {
        let values = [-20.0, 20.0, 0.0, 20.0, 200.0, 0.0];
        let mut comp = Compressor::new(48_000.0, values);
        // One time constant reaches 63 % of the way.
        let full = -static_curve(-20.0, 20.0, 0.0, 0.0);
        comp.process(&mut [&mut [1.0; 960]], values);
        assert!((comp.reduction / full - 0.632).abs() < 0.01, "attack {}", comp.reduction / full);
        comp.process(&mut [&mut vec![1.0; 48_000]], values);
        comp.process(&mut [&mut [0.0; 9_600]], values);
        assert!((0.33..0.45).contains(&(comp.reduction / full)), "release {}", comp.reduction / full);
    }

    #[test]
    fn comes_to_rest_in_silence() {
        let values = defaults(&COMP);
        let mut comp = Compressor::new(48_000.0, values);
        comp.process(&mut [&mut [1.0; 4_800]], values);
        for _ in 0..500 {
            comp.process(&mut [&mut [0.0; 1_024]], values);
        }
        assert_eq!((comp.released, comp.reduction), (0.0, 0.0));
    }

    #[test]
    fn channels_share_the_gain() {
        let values = [-30.0, 4.0, 6.0, 1.0, 100.0, 0.0];
        let (mut left, mut right) = (vec![0.8; 4_800], vec![0.1; 4_800]);
        Compressor::new(48_000.0, values).process(&mut [&mut left, &mut right], values);
        assert!((left[4_799] / right[4_799] - 8.0).abs() < 1e-3);
    }

    #[test]
    fn survives_broken_input() {
        let values = defaults(&COMP);
        let mut comp = Compressor::new(48_000.0, values);
        let meters = comp.process(&mut [&mut [f32::NAN, f32::INFINITY]], values);
        // The panel gets these as JSON, which has no infinity.
        assert!([meters.input, meters.output, meters.reduction].iter().all(|m| m.is_finite()), "{meters:?}");
        let mut sound = [0.1; 16];
        comp.process(&mut [&mut sound], values);
        assert!(sound.iter().all(|s| s.is_finite()));
    }
}
