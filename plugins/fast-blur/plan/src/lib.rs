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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Both,
    Horizontal,
    Vertical,
}

impl Direction {
    /// 1 for a blurred axis, 0 for an untouched one.
    pub const fn mask(self) -> (u32, u32) {
        match self {
            Direction::Both => (1, 1),
            Direction::Horizontal => (1, 0),
            Direction::Vertical => (0, 1),
        }
    }
}

/// What the blur sees beyond the edge of the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edges {
    /// Edge pixels continue outwards: the picture stays solid up to its border.
    Repeat,
    /// Nothing: the border itself blurs and the background shows through.
    Transparent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub algorithm: Algorithm,
    pub quality: Quality,
    pub direction: Direction,
    pub edges: Edges,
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
    Down { offset: f32, direction: Direction },
    Up { offset: f32, direction: Direction },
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

/// Transparent space to add on each side, so soft edges have room to fade out.
pub fn padding(settings: Settings) -> (u32, u32) {
    if settings.edges == Edges::Repeat || !settings.radius.is_finite() {
        return (0, 0);
    }
    // Three standard deviations hold practically the whole blur.
    let reach = (1.5 * settings.radius).ceil() as u32 + 1;
    let (x, y) = settings.direction.mask();
    (x * reach, y * reach)
}

/// Passes to run in order. The last one always writes at `size`.
/// Empty means there is nothing to blur.
pub fn plan(settings: Settings, size: Size) -> Vec<Pass> {
    let sigma = settings.radius / 2.0;
    if !sigma.is_finite() || sigma < 0.05 || size.0 == 0 || size.1 == 0 {
        return Vec::new();
    }
    match settings.algorithm {
        Algorithm::DualKawase => {
            kawase(sigma, settings.direction, size).unwrap_or_else(|| separable(sigma, settings, size, gaussian))
        }
        Algorithm::Gaussian => separable(sigma, settings, size, gaussian),
        Algorithm::Box => separable(sigma, settings, size, box_blur),
    }
}

fn gaussian(axis: Axis, sigma: f32) -> Kernel {
    Kernel::Gaussian { axis, sigma }
}

/// `n` whole texels on each side have variance `n(n + 1) / 3`. The rest of the
/// strength comes from a fraction of the next texel.
fn box_blur(axis: Axis, sigma: f32) -> Kernel {
    let variance = sigma * sigma;
    let whole = (((12.0 * variance + 1.0).sqrt() - 1.0) / 2.0).floor();
    let width = 2.0 * whole + 1.0;
    let missing = variance - whole * (whole + 1.0) / 3.0;
    let fraction = width * missing / (2.0 * ((whole + 1.0).powi(2) - variance));
    Kernel::Box { axis, radius: whole + fraction.clamp(0.0, 1.0) }
}

/// Only blurred axes shrink; the other one must stay pixel-exact.
fn level_size(size: Size, direction: Direction, level: u32) -> Size {
    let shrink = |v: u32, mask: u32| v.div_ceil(1 << (level * mask)).max(1);
    let (x, y) = direction.mask();
    (shrink(size.0, x), shrink(size.1, y))
}

/// Blur at reduced resolution, so the cost stays flat as the radius grows.
fn separable(sigma: f32, settings: Settings, size: Size, kernel: fn(Axis, f32) -> Kernel) -> Vec<Pass> {
    let direction = settings.direction;
    let max_sigma = match settings.quality {
        Quality::Fast => 4.0,
        Quality::Balanced => 8.0,
        Quality::High => 16.0,
    };
    let level = (0..MAX_LEVELS).find(|l| sigma / (1u32 << l) as f32 <= max_sigma).unwrap_or(MAX_LEVELS);
    let scale2 = 4f32.powi(level as i32);
    // Resampling already blurs a little: take it off the kernel.
    let resampling = if level == 0 { 0.0 } else { 0.25 * (scale2 - 1.0) + scale2 / 6.0 };
    let level_sigma = ((sigma * sigma - resampling) / scale2).sqrt();
    let small = level_size(size, direction, level);
    let axes: &[Axis] = match direction {
        Direction::Both => &[Axis::X, Axis::Y],
        Direction::Horizontal => &[Axis::X],
        Direction::Vertical => &[Axis::Y],
    };

    let down =
        (1..=level).map(|l| Pass { kernel: Kernel::Down { offset: 1.0, direction }, size: level_size(size, direction, l) });
    let blur = axes.iter().map(|&axis| Pass { kernel: kernel(axis, level_sigma), size: small });
    let restore = (level > 0).then_some(Pass { kernel: Kernel::Copy, size });
    down.chain(blur).chain(restore).collect()
}

/// `None` when the blur is too weak for Dual Kawase to stay steady.
fn kawase(sigma: f32, direction: Direction, size: Size) -> Option<Vec<Pass>> {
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

    let at = |level| level_size(size, direction, level);
    let down = (1..=levels).map(|l| Pass { kernel: Kernel::Down { offset, direction }, size: at(l) });
    let up = (0..levels).rev().map(|l| Pass { kernel: Kernel::Up { offset, direction }, size: at(l) });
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
///
/// `s` is a little wider than `sigma`, because reading whole texels only, and
/// only the nearest ones, makes the blur weaker. Tiny blurs would vanish.
pub fn gaussian_taps(sigma: f32) -> Taps {
    let pairs = (3.0 * sigma / 2.0).ceil() as i32;
    // Bisection: the variance grows with `s` but has no simple inverse.
    let (low, high) = (0..20).fold((sigma, 1.5 * sigma + 0.5), |(low, high), _| {
        let middle = (low + high) / 2.0;
        if gaussian_variance(middle, pairs) < sigma * sigma { (middle, high) } else { (low, middle) }
    });
    let s = (low + high) / 2.0;
    let k = 1.0 / (2.0 * s * s);
    Taps { pairs, params: [(-k).exp(), (-2.0 * k).exp(), 0.0, 0.0] }
}

/// Variance the shader really reaches when it reads `2 * pairs` texels per side.
fn gaussian_variance(s: f32, pairs: i32) -> f32 {
    let (spread, total) = (1..=2 * pairs).fold((0.0, 1.0), |(spread, total), i| {
        let distance2 = (i * i) as f32;
        let weight = 2.0 * (-distance2 / (2.0 * s * s)).exp();
        (spread + distance2 * weight, total + weight)
    });
    spread / total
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
        Settings { algorithm, quality, direction: Direction::Both, edges: Edges::Repeat, radius }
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
                                Kernel::Down { offset, .. } | Kernel::Up { offset, .. } => offset,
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
                if let Kernel::Down { offset, .. } = p.kernel {
                    assert!((0.74..=2.26).contains(&offset), "radius {tenth}/10: offset {offset}");
                }
            }
        }
    }

    #[test]
    fn one_direction_never_resizes_the_other_axis() {
        for a in ALGORITHMS {
            for tenth in 1..=3000 {
                let base = settings(a, Quality::Fast, tenth as f32 / 10.0);
                let horizontal = plan(Settings { direction: Direction::Horizontal, ..base }, HD);
                let vertical = plan(Settings { direction: Direction::Vertical, ..base }, HD);
                assert!(horizontal.iter().all(|p| p.size.1 == HD.1));
                assert!(vertical.iter().all(|p| p.size.0 == HD.0));
            }
        }
    }

    #[test]
    fn only_transparent_edges_need_padding() {
        let base = settings(Algorithm::Gaussian, Quality::Fast, 20.0);
        let soft = Settings { edges: Edges::Transparent, ..base };
        assert_eq!(padding(base), (0, 0));
        assert_eq!(padding(soft), (31, 31));
        assert_eq!(padding(Settings { direction: Direction::Horizontal, ..soft }), (31, 0));
    }

    /// Variance of weights read from a texel and its neighbours on both sides.
    fn variance(weights: impl Fn(i32) -> f32) -> f32 {
        let (spread, total) = (1..200).fold((0.0, weights(0)), |(spread, total), i| {
            (spread + 2.0 * (i * i) as f32 * weights(i), total + 2.0 * weights(i))
        });
        spread / total
    }

    #[test]
    fn separable_blurs_have_the_promised_strength() {
        for hundredth in 5..=1600 {
            let sigma = hundredth as f32 / 100.0;
            let Taps { pairs, params: [seed, ..] } = gaussian_taps(sigma);
            let gauss = variance(|i| if i <= 2 * pairs { seed.powi(i * i) } else { 0.0 });
            assert!((gauss.sqrt() / sigma - 1.0).abs() < 0.01, "gaussian {sigma}: {}", gauss.sqrt());

            let Kernel::Box { radius, .. } = box_blur(Axis::X, sigma) else { panic!() };
            let boxed = variance(|i| (radius + 1.0 - i as f32).clamp(0.0, 1.0));
            assert!((boxed.sqrt() / sigma - 1.0).abs() < 0.01, "box {sigma}: {}", boxed.sqrt());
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
