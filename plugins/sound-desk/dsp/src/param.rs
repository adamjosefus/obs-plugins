/// One setting: its name in OBS and in the panel, and its range.
#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub key: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub scale: Scale,
}

/// How a value glides to a new one, and how a slider should feel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Linear,
    Log,
}

impl Param {
    pub const fn linear(key: &'static str, min: f32, max: f32, default: f32) -> Self {
        Self { key, min, max, default, scale: Scale::Linear }
    }

    pub const fn log(key: &'static str, min: f32, max: f32, default: f32) -> Self {
        Self { key, min, max, default, scale: Scale::Log }
    }

    /// Any number in, a usable setting out.
    pub fn sanitize(&self, value: f32) -> f32 {
        if value.is_finite() { value.clamp(self.min, self.max) } else { self.default }
    }
}

pub fn defaults<const N: usize>(params: &[Param; N]) -> [f32; N] {
    params.map(|p| p.default)
}
