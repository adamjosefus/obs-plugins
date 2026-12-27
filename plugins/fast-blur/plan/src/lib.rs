//! Turns blur settings into a list of GPU passes. Pure math, no OBS.
//!
//! Every algorithm aims for the same standard deviation (`sigma = radius / 2`),
//! so switching the algorithm changes look and cost, not the blur strength.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Gaussian,
    Box,
    DualKawase,
}

/// How far the image may be downsampled before Gaussian and Box blur it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Fast,
    Balanced,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub algorithm: Algorithm,
    pub quality: Quality,
    /// Blur radius in source pixels.
    pub radius: f32,
}

pub type Size = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    X,
    Y,
}

/// Distances are in texels of the texture the pass reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kernel {
    Copy,
    Down { offset: f32 },
    Up { offset: f32 },
    Gaussian { axis: Axis, sigma: f32 },
    Box { axis: Axis, radius: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub kernel: Kernel,
    /// Size of the texture this pass writes.
    pub size: Size,
}

const MAX_LEVELS: u32 = 8;
/// Add a Dual Kawase level only above this offset. With a lower limit, offsets
/// drop well below 1 after each new level and the blur pulses as the picture moves.
const MAX_KAWASE_OFFSET: f32 = 2.25;
const MIN_KAWASE_OFFSET: f32 = 0.75;

/// Passes to run in order. The last one always writes at `size`.
/// Empty means there is nothing to blur.
pub fn plan(settings: Settings, size: Size) -> Vec<Pass> {
    let sigma = settings.radius / 2.0;
    if !sigma.is_finite() || sigma < 0.05 || size.0 == 0 || size.1 == 0 {
        return Vec::new();
    }
    match settings.algorithm {
        Algorithm::DualKawase => {
            kawase(sigma, size).unwrap_or_else(|| separable(sigma, settings.quality, size, gaussian))
        }
        Algorithm::Gaussian => separable(sigma, settings.quality, size, gaussian),
        Algorithm::Box => separable(sigma, settings.quality, size, box_blur),
    }
}

fn gaussian(axis: Axis, sigma: f32) -> Kernel {
    Kernel::Gaussian { axis, sigma }
}

/// A box of width `2r + 1` has variance `((2r + 1)^2 - 1) / 12`.
fn box_blur(axis: Axis, sigma: f32) -> Kernel {
    Kernel::Box { axis, radius: ((12.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0 }
}

fn level_size(size: Size, level: u32) -> Size {
    let shrink = |v: u32| v.div_ceil(1 << level).max(1);
    (shrink(size.0), shrink(size.1))
}

/// Blur at reduced resolution, so the cost stays flat as the radius grows.
fn separable(sigma: f32, quality: Quality, size: Size, kernel: fn(Axis, f32) -> Kernel) -> Vec<Pass> {
    let max_sigma = match quality {
        Quality::Fast => 4.0,
        Quality::Balanced => 8.0,
        Quality::High => 16.0,
    };
    let level = (0..MAX_LEVELS).find(|l| sigma / (1u32 << l) as f32 <= max_sigma).unwrap_or(MAX_LEVELS);
    let scale2 = 4f32.powi(level as i32);
    // Resampling already blurs a little: take it off the kernel.
    let resampling = if level == 0 { 0.0 } else { 0.25 * (scale2 - 1.0) + scale2 / 6.0 };
    let level_sigma = ((sigma * sigma - resampling) / scale2).sqrt();
    let small = level_size(size, level);

    let down = (1..=level).map(|l| Pass { kernel: Kernel::Down { offset: 1.0 }, size: level_size(size, l) });
    let blur = [Axis::X, Axis::Y].map(|axis| Pass { kernel: kernel(axis, level_sigma), size: small });
    let restore = (level > 0).then_some(Pass { kernel: Kernel::Copy, size });
    down.chain(blur).chain(restore).collect()
}

/// `None` when the blur is too weak for Dual Kawase to stay steady.
fn kawase(sigma: f32, size: Size) -> Option<Vec<Pass>> {
    let variance = sigma * sigma;
    if variance < kawase_variance(1, MIN_KAWASE_OFFSET) {
        return None;
    }
    let levels = (1..MAX_LEVELS)
        .find(|&n| kawase_variance(n, MAX_KAWASE_OFFSET) >= variance)
        .unwrap_or(MAX_LEVELS);
    // Bisection: the variance grows with the offset but has no simple inverse.
    let (low, high) = (0..24).fold((0.0, 2.0 * MAX_KAWASE_OFFSET), |(low, high), _| {
        let middle = (low + high) / 2.0;
        if kawase_variance(levels, middle) < variance { (middle, high) } else { (low, middle) }
    });
    let offset = (low + high) / 2.0;

    let down = (1..=levels).map(|l| Pass { kernel: Kernel::Down { offset }, size: level_size(size, l) });
    let up = (0..levels).rev().map(|l| Pass { kernel: Kernel::Up { offset }, size: level_size(size, l) });
    Some(down.chain(up).collect())
}

/// Variance of the whole down/up chain along one axis, in source pixels squared.
fn kawase_variance(levels: u32, offset: f32) -> f32 {
    // A bilinear fetch between two texels blurs too: position `t` adds `t(1-t)`.
    let fetch = |t: f32| {
        let f = t - t.floor();
        f * (1.0 - f)
    };
    let both_sides = |centre: f32, d: f32| (fetch(centre - d) + fetch(centre + d)) / 2.0;
    // Down reads texel corners, up reads a quarter texel off centre.
    let down = 0.5 * offset * offset + 0.5 * fetch(0.5) + 0.5 * both_sides(0.5, offset);
    let up = offset * offset / 3.0
        + (4.0 * both_sides(0.25, offset / 2.0) + both_sides(0.25, offset) + fetch(0.25)) / 6.0;
    let all_levels = (4f32.powi(levels as i32) - 1.0) / 3.0;
    all_levels * (down + 4.0 * up)
}

/// Shader inputs for one-sided sampling of a separable kernel. Neighbouring
/// texels are fetched in pairs through bilinear filtering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taps {
    pub pairs: i32,
    pub params: [f32; 4],
}

/// `params`: `exp(-1/2s^2)` and `exp(-1/s^2)`, the seeds of the shader recurrence.
pub fn gaussian_taps(sigma: f32) -> Taps {
    let k = 1.0 / (2.0 * sigma * sigma);
    Taps { pairs: (3.0 * sigma / 2.0).ceil() as i32, params: [(-k).exp(), (-2.0 * k).exp(), 0.0, 0.0] }
}

/// `params`: offset and weight of the fractional edge, and `1 / total weight`.
pub fn box_taps(radius: f32) -> Taps {
    let whole = radius.floor();
    let fraction = radius - whole;
    let (offset, weight) = if whole as u32 % 2 == 1 {
        (whole + fraction / (1.0 + fraction), 1.0 + fraction)
    } else {
        (whole + 1.0, fraction)
    };
    Taps { pairs: whole as i32 / 2, params: [offset, weight, 1.0 / (2.0 * radius + 1.0), 0.0] }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: Size = (1920, 1080);
    const ALGORITHMS: [Algorithm; 3] = [Algorithm::Gaussian, Algorithm::Box, Algorithm::DualKawase];
    const QUALITIES: [Quality; 3] = [Quality::Fast, Quality::Balanced, Quality::High];

    fn settings(algorithm: Algorithm, quality: Quality, radius: f32) -> Settings {
        Settings { algorithm, quality, radius }
    }

    #[test]
    fn zero_radius_or_size_needs_no_passes() {
        for a in ALGORITHMS {
            assert!(plan(settings(a, Quality::High, 0.0), HD).is_empty());
            assert!(plan(settings(a, Quality::High, f32::NAN), HD).is_empty());
            assert!(plan(settings(a, Quality::High, 10.0), (0, 10)).is_empty());
        }
    }

    #[test]
    fn every_plan_is_finite_and_ends_at_full_size() {
        for a in ALGORITHMS {
            for q in QUALITIES {
                for size in [HD, (1, 1), (3, 1081), (7680, 4320)] {
                    for tenth in 1..=3000 {
                        let passes = plan(settings(a, q, tenth as f32 / 10.0), size);
                        assert!(passes.len() <= 2 * MAX_LEVELS as usize);
                        assert_eq!(passes.last().unwrap().size, size);
                        for p in passes {
                            let value = match p.kernel {
                                Kernel::Copy => 1.0,
                                Kernel::Down { offset } | Kernel::Up { offset } => offset,
                                Kernel::Gaussian { sigma, .. } => sigma,
                                Kernel::Box { radius, .. } => radius,
                            };
                            assert!(value.is_finite() && (0.0..=30.0).contains(&value), "{a:?} {q:?} {tenth} {p:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn gaussian_cost_does_not_grow_with_radius() {
        for tenth in 1..=3000 {
            for p in plan(settings(Algorithm::Gaussian, Quality::High, tenth as f32 / 10.0), HD) {
                if let Kernel::Gaussian { sigma, .. } = p.kernel {
                    assert!(gaussian_taps(sigma).pairs <= 24);
                }
            }
        }
    }

    #[test]
    fn kawase_offsets_stay_in_the_stable_range() {
        for tenth in 1..=3000 {
            for p in plan(settings(Algorithm::DualKawase, Quality::Fast, tenth as f32 / 10.0), HD) {
                if let Kernel::Down { offset } = p.kernel {
                    assert!((0.74..=2.26).contains(&offset), "radius {tenth}/10: offset {offset}");
                }
            }
        }
    }

    #[test]
    fn box_weights_sum_to_one() {
        for r in [0.0f32, 0.3, 1.0, 1.7, 2.0, 2.5, 9.9] {
            let Taps { pairs, params: [_, edge, inv_total, _] } = box_taps(r);
            let total = 1.0 + 2.0 * (2.0 * pairs as f32 + edge);
            assert!((total * inv_total - 1.0).abs() < 1e-5, "radius {r}");
        }
    }
}
