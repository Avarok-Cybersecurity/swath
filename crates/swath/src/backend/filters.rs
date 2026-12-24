//! Filter adapters to `swath_core::ops`.
use std::sync::Arc;

use swath_core::ops::{self as core, ConvRows, Mask};
use swath_core::strip::RowSource;
use swath_core::{Error, Executor, Image, Pixels};

use super::enums::precision;
use crate::ops::check::Fused;
use crate::ops::{Precision, SharpenOptions};

/// `gaussblur`.
pub(crate) fn gaussblur(
    img: &Image,
    sigma: f64,
    min_ampl: f64,
    p: Precision,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    core::gaussblur(img, sigma, min_ampl, precision(p), ex)
}

/// `sharpen`.
pub(crate) fn sharpen(img: &Image, o: &SharpenOptions, ex: &dyn Executor) -> Result<Image, Error> {
    let p = core::Sharpen {
        sigma: o.sigma,
        x1: o.x1,
        y2: o.y2,
        y3: o.y3,
        m1: o.m1,
        m2: o.m2,
    };
    core::sharpen(img, &p, ex)
}

/// A matrix image as a mask (scale 1, offset 0: the header of `image_new_matrix_from_array`).
fn mask(m: &Image, scale: f64, offset: f64) -> Result<Mask, Error> {
    let coeffs = match m.pixels() {
        Pixels::U8(v) => v.iter().map(|&s| f64::from(s)).collect(),
        Pixels::U16(v) => v.iter().map(|&s| f64::from(s)).collect(),
        Pixels::F32(v) => v.iter().map(|&s| f64::from(s)).collect(),
        Pixels::F64(v) => v.clone(),
    };
    if m.bands() != 1 {
        return Err(Error::new("conv", "mask must have one band"));
    }
    Mask::new(
        m.width() as usize,
        m.height() as usize,
        scale,
        offset,
        coeffs,
    )
}

/// `conv`. `layers` and `cluster` only matter for `Approximate`, which the core refuses.
pub(crate) fn conv(
    img: &Image,
    m: &Image,
    (scale, offset): (f64, f64),
    p: Precision,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    core::conv(img, &mask(m, scale, offset)?, precision(p), ex)
}

/// [`conv`] as rows, where the exact uchar kernel takes the mask.
pub(crate) fn conv_rows(
    src: Arc<dyn RowSource>,
    m: &Image,
    (scale, offset): (f64, f64),
    p: Precision,
) -> Fused {
    let rows = ConvRows::new(src, &mask(m, scale, offset)?, precision(p))?;
    Ok(rows.map(|r| Arc::new(r) as Arc<dyn RowSource>))
}
