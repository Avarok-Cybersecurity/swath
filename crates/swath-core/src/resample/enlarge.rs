//! The enlarging stage: bilinear/bicubic/nearest interpolation tables (03 §6) and how they
//! combine with a shrinking axis.

use crate::resample::axis::{kernel_table, AxisPlan, BoxStep};
use crate::resample::kernel::Kernel;
use crate::resample::table::{IntRule, Phase, Precision, Table};
use crate::Error;

/// When one axis enlarges and the other shrinks, the shrunk axis is also resampled by the
/// enlarging stage at `x = j + (S - 1) / 2`, `S` its total shrink (black-box: the composite's
/// impulse responses factor exactly into reduce × this bicubic shift, residual 4e-16).
pub(crate) fn mix_axes(
    h: &mut AxisPlan,
    v: &mut AxisPlan,
    (hscale, vscale): (f64, f64),
    kernel: Kernel,
    prec: Precision,
) -> Result<(), Error> {
    let (down, scale) = if hscale > 1.0 && vscale < 1.0 {
        (v, vscale)
    } else if vscale > 1.0 && hscale < 1.0 {
        (h, hscale)
    } else {
        return Ok(());
    };
    if scale.is_nan() || scale <= 0.0 {
        return Err(Error::new(
            "resize",
            "cannot mix a zero scale with enlarging",
        ));
    }
    let s = 1.0 / scale;
    let m = down.out_len;
    let offset = (s - 1.0) / 2.0;
    let kernel = kernel.for_upscale();
    down.interp = Some(interpolation_table(m, m, kernel, prec, |j| {
        j as f64 + offset
    })?);
    Ok(())
}

/// Enlarging: `x = (j + 0.5) / scale - 0.5`, no re-centring (03 §6).
pub(crate) fn upscale_axis(
    n: usize,
    m: usize,
    scale: f64,
    kernel: Kernel,
    prec: Precision,
) -> Result<AxisPlan, Error> {
    let table = interpolation_table(n, m, kernel, prec, |j| (j as f64 + 0.5) / scale - 0.5)?;
    Ok(AxisPlan {
        boxing: BoxStep::None,
        table: None,
        interp: Some(table),
        out_len: m,
    })
}

/// The enlarging interpolators sampled at `x(j)`: nearest, bilinear or bicubic (03 §6).
fn interpolation_table(
    n: usize,
    m: usize,
    kernel: Kernel,
    prec: Precision,
    x: impl Fn(usize) -> f64,
) -> Result<Table, Error> {
    match kernel {
        // Ties go down: index ceil(x - 0.5). Residual cases: docs/design/resample-residuals.md.
        Kernel::Nearest => Table::build(n, m, 1, IntRule::Truncate, |j, b| {
            b[0] = 1.0;
            Ok(libm::ceil(x(j) - 0.5) as i64)
        }),
        // Bilinear: exact fraction for every format, complementary integer weights.
        Kernel::Linear => kernel_table(n, m, kernel, 1.0, Phase::Exact, IntRule::Complement, x),
        _ => kernel_table(n, m, kernel, 1.0, prec.phase(), prec.bicubic_rule(), x),
    }
}
