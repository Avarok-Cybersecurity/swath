//! The sharpening curve of `sharpen`, tabulated over every possible difference.
use alloc::vec::Vec;

use super::sharpen::Sharpen;

/// L* to LabS L units.
pub(crate) const L_SCALE: f64 = 327.67;

/// Smallest difference the table covers (L and its blur both lie in 0..=32767, plus the bias).
pub(crate) const D_MIN: i32 = -32768;

/// `curve(d)` for every `d` in `D_MIN..=32768`, in LabS units, rounded half up.
pub(crate) fn table(p: &Sharpen) -> Vec<i32> {
    (D_MIN..=32768)
        .map(|d| libm::floor(curve(p, d as f64 / L_SCALE) * L_SCALE + 0.5) as i32)
        .collect()
}

/// The curve in L* units: slope `m1` up to `x1`, slope `m2` beyond (continuous at `x1`),
/// capped at `+y2` (brightening) and `−y3` (darkening).
pub(crate) fn curve(p: &Sharpen, d: f64) -> f64 {
    let ad = d.abs();
    let y = if ad <= p.x1 {
        p.m1 * ad
    } else {
        p.m1 * p.x1 + p.m2 * (ad - p.x1)
    };
    if d >= 0.0 {
        y.min(p.y2)
    } else {
        -y.min(p.y3)
    }
}
