//! Convolution masks and the Gaussian mask (`gaussmat`).
use alloc::vec::Vec;

use crate::ops::Precision;
use crate::Error;

/// A convolution mask: `width × height` coefficients, row-major. The result of a convolution
/// is `Σ coefficient · pixel / scale + offset`. The mask's centre is at (`width / 2`,
/// `height / 2`), integer division, as the reference places it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    width: usize,
    height: usize,
    /// Divisor of the weighted sum.
    pub scale: f64,
    /// Added after dividing.
    pub offset: f64,
    coeffs: Vec<f64>,
}

impl Mask {
    /// Builds a mask, checking that `coeffs` has `width × height` finite values and that
    /// `scale` is finite and non-zero.
    pub fn new(
        width: usize,
        height: usize,
        scale: f64,
        offset: f64,
        coeffs: Vec<f64>,
    ) -> Result<Self, Error> {
        let ok = width > 0
            && height > 0
            && width.checked_mul(height) == Some(coeffs.len())
            && coeffs.iter().all(|c| c.is_finite())
            && scale.is_finite()
            && scale != 0.0
            && offset.is_finite();
        if !ok {
            return Err(Error::new("conv", "bad mask"));
        }
        Ok(Self {
            width,
            height,
            scale,
            offset,
            coeffs,
        })
    }

    /// Columns.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Rows.
    pub fn height(&self) -> usize {
        self.height
    }

    /// The coefficients, row-major.
    pub fn coeffs(&self) -> &[f64] {
        &self.coeffs
    }

    /// True when every coefficient and the scale are whole numbers.
    pub(crate) fn is_integral(&self) -> bool {
        let whole = |v: f64| libm::floor(v) == v && v.abs() < 1e9;
        self.coeffs.iter().all(|&c| whole(c)) && whole(self.scale)
    }
}

/// The 1-D Gaussian `g(x) = exp(−x² / 2σ²)` for integer x, kept while `g(x) ≥ min_ampl`, as
/// `(taps, scale)`. With `Precision::Integer` the taps are `round(20·g)`; otherwise exact. The
/// scale is the sum of the taps. σ = 1, integer: `[12, 20, 12] / 44`.
///
/// Fails for σ ≤ 0 or not finite, for `min_ampl` outside (0, 1], and for masks wider than
/// `max_taps`.
pub fn gaussmat(
    sigma: f64,
    min_ampl: f64,
    precision: Precision,
    max_taps: usize,
) -> Result<(Vec<f64>, f64), Error> {
    if !(sigma.is_finite() && sigma > 0.0) {
        return Err(Error::new("gaussmat", "parameter sigma not set"));
    }
    if !(min_ampl > 0.0 && min_ampl <= 1.0) {
        return Err(Error::new("gaussmat", "parameter min_ampl not set"));
    }
    let mut half = Vec::new();
    loop {
        let x = half.len() as f64;
        let g = libm::exp(-x * x / (2.0 * sigma * sigma));
        if g < min_ampl {
            break;
        }
        if 2 * half.len() + 1 > max_taps {
            return Err(Error::new("gaussmat", "mask too large"));
        }
        half.push(match precision {
            Precision::Integer => libm::floor(20.0 * g + 0.5),
            _ => g,
        });
    }
    let taps: Vec<f64> = half
        .iter()
        .skip(1)
        .rev()
        .chain(half.iter())
        .copied()
        .collect();
    let scale = taps.iter().sum();
    Ok((taps, scale))
}
