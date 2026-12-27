//! Sound processing for Sound Desk. Pure math, no OBS.

mod compressor;
mod eq;
mod param;
mod spectrum;

pub use compressor::{COMP, CompMeters, CompValues, Compressor, static_curve};
pub use eq::{EQ, Eq, EqValues};
pub use param::{Param, Scale, defaults};
pub use spectrum::{BANDS, Tap};
