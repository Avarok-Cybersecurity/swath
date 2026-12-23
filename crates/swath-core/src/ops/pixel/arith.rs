//! `invert` and `linear`.
use alloc::vec::Vec;

use crate::ops::sample::{dims, expand_vector, rebuild, Sample};
use crate::{Error, Image, Pixels};

/// Inverts every sample: `255 − x` for uchar, `65535 − x` for ushort, `−x` for floats.
pub fn invert(img: &Image) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    let pixels = match img.pixels() {
        Pixels::U8(v) => Pixels::U8(v.iter().map(|&x| 255 - x).collect()),
        Pixels::U16(v) => Pixels::U16(v.iter().map(|&x| 65535 - x).collect()),
        Pixels::F32(v) => Pixels::F32(v.iter().map(|&x| -x).collect()),
        Pixels::F64(v) => Pixels::F64(v.iter().map(|&x| -x).collect()),
    };
    rebuild(img, w, h, b, img.interpretation, pixels)
}

/// `a·x + b` per band. `a` and `b` each have length 1 or the band count; a 1-band image with
/// longer vectors becomes that many bands. Output is float (double for double input) unless
/// `uchar` is set, in which case values truncate toward zero and clamp to 0..=255.
///
/// Fails with `linear: vector must have 1 or N elements`.
pub fn linear(img: &Image, a: &[f64], b: &[f64], uchar: bool) -> Result<Image, Error> {
    let (w, h, bands) = dims(img);
    let n = if bands == 1 {
        a.len().max(b.len()).max(1)
    } else {
        bands
    };
    let (a, b) = (expand_vector(a, n)?, expand_vector(b, n)?);
    let pixels = match img.pixels() {
        Pixels::U8(v) => apply(v, bands, &a, &b, uchar, false),
        Pixels::U16(v) => apply(v, bands, &a, &b, uchar, false),
        Pixels::F32(v) => apply(v, bands, &a, &b, uchar, false),
        Pixels::F64(v) => apply(v, bands, &a, &b, uchar, true),
    };
    rebuild(img, w, h, n, img.interpretation, pixels)
}

fn apply<T: Sample>(
    src: &[T],
    bands: usize,
    a: &[f64],
    b: &[f64],
    uchar: bool,
    double: bool,
) -> Pixels {
    let n = a.len();
    let value =
        |i: usize, k: usize| a[k] * src[i * bands + if bands == 1 { 0 } else { k }].to_f64() + b[k];
    let count = src.len() / bands;
    if uchar {
        Pixels::U8(collect(count, n, |i, k| u8::cast(value(i, k))))
    } else if double {
        Pixels::F64(collect(count, n, value))
    } else {
        Pixels::F32(collect(count, n, |i, k| value(i, k) as f32))
    }
}

fn collect<T>(count: usize, n: usize, f: impl Fn(usize, usize) -> T) -> Vec<T> {
    let mut out = Vec::with_capacity(count * n);
    for i in 0..count {
        for k in 0..n {
            out.push(f(i, k));
        }
    }
    out
}
