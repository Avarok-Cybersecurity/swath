//! `gaussblur`: separable Gaussian blur.
use alloc::vec::Vec;
use core::marker::PhantomData;

use super::arith::{ExactInt, FixedU8, Float};
use super::engine::{separable, Geom};
use super::mask::gaussmat;
use crate::ops::sample::{dims, rebuild};
use crate::ops::Precision;
use crate::{Error, Executor, Image, Pixels};

/// Widest Gaussian accepted (radius 50000 pixels; σ = 1000 with min_ampl 0.001 needs 3717).
pub(crate) const MAX_TAPS: usize = 100_001;

/// Blurs with a Gaussian of standard deviation `sigma` (0..=1000; 0 returns the image
/// unchanged), truncated where it falls below `min_ampl` (0.001..=1), applied horizontally then
/// vertically with copy-extended edges.
///
/// `Precision::Integer` uses taps `round(20·g)` for every format; uchar and ushort keep their
/// format, rounding after each pass (uchar with the reference's fixed-point weights, see
/// [`FixedU8`]). `Precision::Float` uses the exact Gaussian and outputs float for integer
/// input. `Precision::Approximate` is not implemented.
pub fn gaussblur<E: Executor + ?Sized>(
    img: &Image,
    sigma: f64,
    min_ampl: f64,
    precision: Precision,
    exec: &E,
) -> Result<Image, Error> {
    if !(0.0..=1000.0).contains(&sigma) {
        return Err(Error::new("gaussblur", "parameter sigma not set"));
    }
    if !(0.001..=1.0).contains(&min_ampl) {
        return Err(Error::new("gaussblur", "parameter min_ampl not set"));
    }
    if precision == Precision::Approximate {
        return Err(Error::new(
            "gaussblur",
            "approximate precision is not implemented",
        ));
    }
    if sigma == 0.0 {
        return Ok(img.clone());
    }
    let (taps, scale) = gaussmat(sigma, min_ampl, precision, MAX_TAPS)?;
    let (w, h, b) = dims(img);
    let pixels = blur_pixels(
        img.pixels(),
        Geom { w, h, b },
        &taps,
        scale,
        precision,
        exec,
    );
    rebuild(img, w, h, b, img.interpretation, pixels)
}

/// Blurs `pixels` with the 1-D `taps` (sum `scale`) in both directions.
pub(crate) fn blur_pixels<E: Executor + ?Sized>(
    pixels: &Pixels,
    g: Geom,
    taps: &[f64],
    scale: f64,
    precision: Precision,
    exec: &E,
) -> Pixels {
    let norm = |t: &f64| (t / scale) as f32;
    let float = Float::<f32, f32> {
        inv_scale: 1.0,
        offset: 0.0,
        _i: PhantomData,
    };
    match (pixels, precision) {
        (Pixels::U8(v), Precision::Integer) => {
            let (coeffs, shift) = fixed_taps(taps, scale);
            let arith = FixedU8 {
                shift,
                bias: if shift == 0 { 0 } else { 1 << (shift - 1) },
            };
            Pixels::U8(separable(exec, v, g, &coeffs, &arith))
        }
        (Pixels::U16(v), Precision::Integer) => {
            let coeffs: Vec<i64> = taps.iter().map(|&t| t as i64).collect();
            let arith = ExactInt::<u16> {
                scale: scale as i64,
                offset: 0,
                lo: 0,
                hi: 65535,
                _t: PhantomData,
            };
            Pixels::U16(separable(exec, v, g, &coeffs, &arith))
        }
        (Pixels::U8(v), _) => {
            let f: Vec<f32> = v.iter().map(|&x| x as f32).collect();
            Pixels::F32(separable(
                exec,
                &f,
                g,
                &taps.iter().map(norm).collect::<Vec<_>>(),
                &float,
            ))
        }
        (Pixels::U16(v), _) => {
            let f: Vec<f32> = v.iter().map(|&x| x as f32).collect();
            Pixels::F32(separable(
                exec,
                &f,
                g,
                &taps.iter().map(norm).collect::<Vec<_>>(),
                &float,
            ))
        }
        (Pixels::F32(v), _) => Pixels::F32(separable(
            exec,
            v,
            g,
            &taps.iter().map(norm).collect::<Vec<_>>(),
            &float,
        )),
        (Pixels::F64(v), _) => {
            let arith = Float::<f64, f64> {
                inv_scale: 1.0,
                offset: 0.0,
                _i: PhantomData,
            };
            Pixels::F64(separable(
                exec,
                v,
                g,
                &taps.iter().map(|t| t / scale).collect::<Vec<_>>(),
                &arith,
            ))
        }
    }
}

/// Fixed-point weights for 8-bit passes: `round(tap / scale · 2^k)` with the largest k that
/// keeps every weight below 64 (fitted black-box to the reference on 48 random cases, exact).
pub(crate) fn fixed_taps(taps: &[f64], scale: f64) -> (Vec<i32>, u32) {
    let max = taps.iter().fold(0.0f64, |m, t| m.max((t / scale).abs()));
    let mut k = 0u32;
    while k < 24 && max * libm::ldexp(1.0, k as i32 + 1) < 64.0 {
        k += 1;
    }
    let unit = libm::ldexp(1.0, k as i32);
    (
        taps.iter()
            .map(|t| libm::floor(t / scale * unit + 0.5) as i32)
            .collect(),
        k,
    )
}
