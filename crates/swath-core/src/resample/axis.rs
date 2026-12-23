//! One-axis plans: which box step and which weight table turn `n` input samples into `m`
//! output samples (docs/spec/03-behaviour-resize.md §1–§7).
use crate::resample::downscale::downscale_axis;
use crate::resample::enlarge::upscale_axis;
use crate::resample::kernel::Kernel;
use crate::resample::table::{normalise, IntRule, Phase, Precision, Table};
use crate::Error;

/// Integer pre-shrink of one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoxStep {
    /// No pre-shrink.
    None,
    /// Average blocks of `k`; a kept partial last block is padded with the edge sample.
    Average { k: usize, size: BoxSize },
    /// Keep sample `k·b` of block `b` (nearest kernel); floor length.
    Subsample { k: usize },
}

impl BoxStep {
    /// Length after this step.
    pub(crate) fn out_len(self, n: usize) -> usize {
        match self {
            BoxStep::None => n,
            BoxStep::Average {
                k,
                size: BoxSize::Ceil,
            } => n.div_ceil(k),
            BoxStep::Average {
                k,
                size: BoxSize::Round,
            } => (2 * n + k) / (2 * k),
            BoxStep::Subsample { k } => n / k,
        }
    }
}

/// How many blocks a box step keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoxSize {
    /// `round(n / k)`: integer `shrink` (black-box: 53 px / 2 → 27, / 7 → 8).
    Round,
    /// `ceil(n / k)`: `ceil` option, and the box part of `resize` (03 §3).
    Ceil,
}

/// Everything one axis needs: an optional box step, an optional reduce table, then an optional
/// interpolation table (the enlarging stage, which runs after both axes are reduced).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AxisPlan {
    pub boxing: BoxStep,
    pub table: Option<Table>,
    pub interp: Option<Table>,
    pub out_len: usize,
}

impl AxisPlan {
    pub(crate) fn identity(n: usize) -> AxisPlan {
        AxisPlan {
            boxing: BoxStep::None,
            table: None,
            interp: None,
            out_len: n,
        }
    }

    pub(crate) fn reduced(boxing: BoxStep, table: Table) -> AxisPlan {
        let out_len = table.out_len;
        AxisPlan {
            boxing,
            table: Some(table),
            interp: None,
            out_len,
        }
    }
}

/// `floor(x + 0.5)`, the reference rounding of sizes.
pub(crate) fn round_half_up(x: f64) -> f64 {
    libm::floor(x + 0.5)
}

/// Kernel weights for centres `centre(j)` in an input of `n`, kernel stretched by `stretch`.
pub(crate) fn kernel_table(
    n: usize,
    m: usize,
    kernel: Kernel,
    stretch: f64,
    phase: Phase,
    rule: IntRule,
    centre: impl Fn(usize) -> f64,
) -> Result<Table, Error> {
    if kernel == Kernel::Nearest {
        return Table::build(n, m, 1, rule, |j, b| {
            b[0] = 1.0;
            Ok(libm::floor(centre(j) + 0.5) as i64)
        });
    }
    let radius = kernel.support() * stretch;
    let raw_taps = libm::ceil(2.0 * radius) as usize;
    Table::build(n, m, raw_taps.max(1), rule, |j, b| {
        let c = phase.apply(centre(j));
        let lo = libm::floor(c - radius) as i64 + 1;
        for (i, w) in b.iter_mut().enumerate() {
            *w = kernel.eval(((lo + i as i64) as f64 - c) / stretch);
        }
        normalise(b)?;
        Ok(lo)
    })
}

/// `reduceh`/`reducev` on one axis: shrink `s >= 1`, `m = round(n / s)` (03 §1–§2); `gap > 0`
/// adds the integer box pre-shrink of `resize` (03 §3).
pub(crate) fn reduce_axis(
    n: usize,
    s: f64,
    kernel: Kernel,
    gap: f64,
    prec: Precision,
) -> Result<AxisPlan, Error> {
    if !s.is_finite() || s < 1.0 || !gap.is_finite() || gap < 0.0 {
        return Err(Error::new("reduce", "shrink factor must be >= 1"));
    }
    if s == 1.0 {
        return Ok(AxisPlan::identity(n));
    }
    let m = (round_half_up(n as f64 / s) as usize).max(1);
    // Nearest reduce samples directly; the gap's subsampling belongs to `resize` (03 §7).
    if kernel == Kernel::Nearest {
        let shift = (n as f64 - m as f64 * s) / 2.0;
        let table = kernel_table(n, m, kernel, s, prec.phase(), IntRule::Truncate, |j| {
            (j as f64 + 0.5) * s - 0.5 + shift
        })?;
        return Ok(AxisPlan::reduced(BoxStep::None, table));
    }
    downscale_axis(n, m, s, kernel, gap, prec.phase())
}

/// One axis of `resize`, downscale or upscale (03 §3, §6, §7). `scale` must be finite and >= 0.
pub(crate) fn resize_axis(
    n: usize,
    scale: f64,
    kernel: Kernel,
    gap: f64,
    prec: Precision,
) -> Result<AxisPlan, Error> {
    if !scale.is_finite() || scale < 0.0 || !gap.is_finite() || gap < 0.0 {
        return Err(Error::new("resize", "bad scale or gap"));
    }
    if scale == 1.0 {
        return Ok(AxisPlan::identity(n));
    }
    let m = (round_half_up(n as f64 * scale) as usize).max(1);
    if scale > 1.0 {
        return upscale_axis(n, m, scale, kernel.for_upscale(), prec);
    }
    let s_total = if scale > 0.0 {
        1.0 / scale
    } else {
        n as f64 / m as f64
    };
    downscale_axis(n, m, s_total, kernel, gap, prec.phase())
}

/// `shrinkh`/`shrinkv` with an integer factor (box average).
pub(crate) fn shrink_axis(n: usize, k: usize, size: BoxSize) -> Result<AxisPlan, Error> {
    if k == 0 {
        return Err(Error::new("shrink", "shrink factor must be >= 1"));
    }
    if k == 1 {
        return Ok(AxisPlan::identity(n));
    }
    let boxing = BoxStep::Average { k, size };
    let out_len = boxing.out_len(n);
    if out_len == 0 {
        return Err(Error::new("shrink", "image has shrunk to nothing"));
    }
    Ok(AxisPlan {
        boxing,
        table: None,
        interp: None,
        out_len,
    })
}
