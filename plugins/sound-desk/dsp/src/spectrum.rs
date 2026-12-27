//! Live spectrum. The audio thread only copies samples into a ring; whoever
//! draws the picture does the math.

use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

/// Number of points, spread evenly by pitch from 20 Hz to 20 kHz.
pub const BANDS: usize = 96;
const SIZE: usize = 4096;
const RING: usize = SIZE * 2;
const FLOOR: f32 = -120.0;
const LOUDEST: f32 = 24.0;

pub struct Tap {
    samples: Box<[AtomicU32]>,
    written: AtomicUsize,
}

impl Default for Tap {
    fn default() -> Self {
        Self { samples: (0..RING).map(|_| AtomicU32::new(0)).collect(), written: AtomicUsize::new(0) }
    }
}

impl Tap {
    /// Stores the mix of all channels. Never blocks or allocates.
    pub fn write(&self, channels: &[&mut [f32]]) {
        let frames = channels.iter().map(|c| c.len()).max().unwrap_or(0);
        let count = channels.iter().filter(|c| !c.is_empty()).count().max(1) as f32;
        let start = self.written.load(Relaxed);
        for i in 0..frames {
            let mix = channels.iter().filter_map(|c| c.get(i)).sum::<f32>() / count;
            self.samples[(start + i) % RING].store(mix.to_bits(), Relaxed);
        }
        self.written.store(start + frames, Release);
    }

    /// Total samples written. Stands still when the source is silent or hidden.
    pub fn written(&self) -> usize {
        self.written.load(Acquire)
    }

    /// Level of each band in dB, where a full-scale sine is 0.
    pub fn analyze(&self, rate: f32) -> [f32; BANDS] {
        let end = self.written() + RING;
        let mut re: Vec<f32> = (0..SIZE)
            .map(|i| {
                let window = 0.5 - 0.5 * (2.0 * PI * i as f32 / SIZE as f32).cos();
                let sample = f32::from_bits(self.samples[(end - SIZE + i) % RING].load(Relaxed));
                if sample.is_finite() { sample * window } else { 0.0 }
            })
            .collect();
        let mut im = vec![0.0; SIZE];
        fft(&mut re, &mut im);

        let bin_width = rate / SIZE as f32;
        let power = |bin: usize| re[bin] * re[bin] + im[bin] * im[bin];
        let edge = |i: f32| 20.0 * 1000f32.powf(i / (BANDS - 1) as f32) / bin_width;
        std::array::from_fn(|i| {
            let last = (SIZE / 2 - 1) as f32;
            let (from, to) = (edge(i as f32 - 0.5).min(last), edge(i as f32 + 0.5).min(last));
            let level = if to - from < 1.0 {
                // Low notes are narrower than one bin: blend the neighbours.
                let middle = edge(i as f32).min(last - 1.0);
                let (bin, part) = (middle as usize, middle.fract());
                power(bin) * (1.0 - part) + power(bin + 1) * part
            } else {
                (from.ceil() as usize..=to as usize).map(power).fold(0.0, f32::max)
            };
            // A Hann window passes half of the amplitude.
            (10.0 * level.max(1e-20).log10() - 20.0 * (SIZE as f32 / 4.0).log10()).clamp(FLOOR, LOUDEST)
        })
    }
}

/// In-place radix-2 FFT. The length must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let twiddles: Vec<(f32, f32)> = (0..n / 2).map(|i| (-2.0 * PI * i as f32 / n as f32).sin_cos()).collect();
    let mut half = 1;
    while half < n {
        for start in (0..n).step_by(half * 2) {
            for k in 0..half {
                let (sin, cos) = twiddles[k * (n / 2 / half)];
                let (a, b) = (start + k, start + k + half);
                let (x, y) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        half *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band_of(frequency: f32) -> usize {
        ((frequency / 20.0).ln() / 1000f32.ln() * (BANDS - 1) as f32).round() as usize
    }

    #[test]
    fn sine_peaks_in_its_band_at_its_level() {
        for frequency in [100.0, 1_000.0, 10_000.0] {
            let tap = Tap::default();
            for block in 0..10 {
                let mut sound: Vec<f32> = (0..1024)
                    .map(|i| 0.5 * (2.0 * std::f64::consts::PI * f64::from(frequency) * f64::from(block * 1024 + i) / 48_000.0).sin() as f32)
                    .collect();
                tap.write(&[&mut sound]);
            }
            let bands = tap.analyze(48_000.0);
            let loudest = (0..BANDS).max_by(|&a, &b| bands[a].total_cmp(&bands[b])).unwrap();
            assert!(loudest.abs_diff(band_of(frequency)) <= 1, "{frequency} Hz in band {loudest}");
            assert!((bands[loudest] + 6.0).abs() < 2.0, "{frequency} Hz at {} dB", bands[loudest]);
        }
    }

    #[test]
    fn stays_finite_for_broken_input() {
        let tap = Tap::default();
        tap.write(&[&mut [f32::MAX, f32::MIN, f32::INFINITY, f32::NAN].repeat(2_048)]);
        assert!(tap.analyze(48_000.0).iter().all(|level| level.is_finite()));
    }

    #[test]
    fn silence_is_silent() {
        assert!(Tap::default().analyze(44_100.0).iter().all(|&level| level == FLOOR));
    }
}
