//! Downscaling one axis: an optional integer box step, then a reduce whose centres come from the
//! original grid (docs/spec/03-behaviour-resize.md §3; nearest from
//! docs/design/resample-residuals.md).
use crate::resample::axis::{kernel_table, round_half_up, AxisPlan, BoxSize, BoxStep};
use crate::resample::kernel::Kernel;
use crate::resample::table::{IntRule, Phase};
use crate::Error;

/// Box shrink by `floor((n / m) / gap)` and a reduce whose centres come from the original grid.
pub(crate) fn downscale_axis(
    n: usize,
    m: usize,
    s_total: f64,
    kernel: Kernel,
    gap: f64,
    phase: Phase,
) -> Result<AxisPlan, Error> {
    let ratio = n as f64 / m as f64;
    if kernel == Kernel::Nearest {
        return nearest_downscale(n, ratio, s_total, gap, phase);
    }
    let k = if gap > 0.0 {
        (libm::floor(ratio / gap) as usize).max(1)
    } else {
        1
    };
    box_reduce(n, m, s_total, k, kernel, phase)
}

/// Box-average by `k` (ceil length), then reduce to `m` with centres from the original grid
/// (03 §3): `c_j = ((j + 0.5)·S − 0.5 + (n − m·S)/2 − (k − 1)/2) / k`.
pub(crate) fn box_reduce(
    n: usize,
    m: usize,
    s_total: f64,
    k: usize,
    kernel: Kernel,
    phase: Phase,
) -> Result<AxisPlan, Error> {
    let r = s_total / k as f64;
    let boxing = if k > 1 {
        BoxStep::Average {
            k,
            size: BoxSize::Ceil,
        }
    } else {
        BoxStep::None
    };
    let nb = boxing.out_len(n);
    let shift = (n as f64 - m as f64 * s_total) / 2.0;
    let half_block = (k as f64 - 1.0) / 2.0;
    let centre = |j: usize| ((j as f64 + 0.5) * s_total - 0.5 + shift - half_block) / k as f64;
    let table = kernel_table(nb, m, kernel, r.max(1.0), phase, IntRule::Truncate, centre)?;
    Ok(AxisPlan::reduced(boxing, table))
}

/// Nearest shrinking: subsample by `k` (from the gap, or `floor(S)` when `gap = 0`), then pick
/// `floor(c + 0.5)` on the subsampled grid, whose length `round(n_sub / r)` sets the output
/// (black-box measurements, docs/design/resample-residuals.md).
fn nearest_downscale(
    n: usize,
    ratio: f64,
    s_total: f64,
    gap: f64,
    phase: Phase,
) -> Result<AxisPlan, Error> {
    let k = if gap > 0.0 {
        libm::floor(ratio / gap)
    } else {
        libm::floor(s_total)
    };
    let k = (k as usize).max(1);
    let boxing = if k > 1 {
        BoxStep::Subsample { k }
    } else {
        BoxStep::None
    };
    let nb = boxing.out_len(n);
    let r = s_total / k as f64;
    let m = round_half_up(nb as f64 / r);
    if m.is_nan() || m < 1.0 {
        return Err(Error::new("subsample", "parameter yfac not set"));
    }
    let m = m as usize;
    let shift = (nb as f64 - m as f64 * r) / 2.0;
    let table = kernel_table(nb, m, Kernel::Nearest, r, phase, IntRule::Truncate, |j| {
        (j as f64 + 0.5) * r - 0.5 + shift
    })?;
    Ok(AxisPlan::reduced(boxing, table))
}
