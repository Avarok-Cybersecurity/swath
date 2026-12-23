//! Alpha: `flatten`, `premultiply`, `unpremultiply`. The last band is alpha.
use alloc::vec::Vec;

use crate::ops::sample::{dims, expand_vector, rebuild, Sample};
use crate::{Error, Image, Interpretation, Pixels};

/// The `max_alpha` the reference uses when the caller leaves it unset (measured): 65535 for
/// `Rgb16` and `Grey16`, 1.0 for `Scrgb`, 255 otherwise. An explicit value is used verbatim.
pub fn default_max_alpha(interpretation: Interpretation) -> f64 {
    match interpretation {
        Interpretation::Rgb16 | Interpretation::Grey16 => 65535.0,
        Interpretation::Scrgb => 1.0,
        _ => 255.0,
    }
}

/// Composites the colour bands over `background` (length 1 or bands − 1) using the last band
/// as alpha: `(c·α + bg·(max − α)) / max`, truncated and clamped for integer formats. The
/// background clamps to the format's range. The output has one band fewer, keeping format and
/// interpretation. Like the reference, the last band is taken as alpha whatever it holds, so
/// check [`Image::has_alpha`] first. A 1-band image is returned unchanged.
pub fn flatten(img: &Image, background: &[f64], max_alpha: f64) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    if b == 1 {
        return Ok(img.clone());
    }
    let bg = expand_vector(background, b - 1)?;
    let pixels = match img.pixels() {
        Pixels::U8(v) => Pixels::U8(over(v, b, &bg, max_alpha)),
        Pixels::U16(v) => Pixels::U16(over(v, b, &bg, max_alpha)),
        Pixels::F32(v) => Pixels::F32(over(v, b, &bg, max_alpha)),
        Pixels::F64(v) => Pixels::F64(over(v, b, &bg, max_alpha)),
    };
    rebuild(img, w, h, b - 1, img.interpretation, pixels)
}

fn over<T: Sample>(src: &[T], b: usize, bg: &[f64], max: f64) -> Vec<T> {
    let bg: Vec<f64> = bg
        .iter()
        .map(|&v| if T::INTEGER { v.clamp(0.0, T::MAX) } else { v })
        .collect();
    let mut out = Vec::with_capacity(src.len() / b * (b - 1));
    for px in src.chunks_exact(b) {
        let a = px[b - 1].to_f64();
        for (c, g) in px[..b - 1].iter().zip(&bg) {
            out.push(T::cast((c.to_f64() * a + g * (max - a)) / max));
        }
    }
    out
}

/// Multiplies the colour bands by `clamp(α, 0, max) / max`. Output is float (double for double
/// input) with alpha copied. A 1-band image is returned unchanged.
pub fn premultiply(img: &Image, max_alpha: f64) -> Result<Image, Error> {
    alpha_scale(img, |c, a| c * a.clamp(0.0, max_alpha) / max_alpha)
}

/// Divides the colour bands by `clamp(α, 0, max) / max`; α = 0 gives 0. Output is float
/// (double for double input) with alpha copied. A 1-band image is returned unchanged.
pub fn unpremultiply(img: &Image, max_alpha: f64) -> Result<Image, Error> {
    alpha_scale(img, |c, a| {
        let a = a.clamp(0.0, max_alpha);
        if a == 0.0 {
            0.0
        } else {
            c * max_alpha / a
        }
    })
}

fn alpha_scale(img: &Image, f: impl Fn(f64, f64) -> f64) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    if b == 1 {
        return Ok(img.clone());
    }
    let pixels = match img.pixels() {
        Pixels::U8(v) => Pixels::F32(scale(v, b, &f)),
        Pixels::U16(v) => Pixels::F32(scale(v, b, &f)),
        Pixels::F32(v) => Pixels::F32(scale(v, b, &f)),
        Pixels::F64(v) => Pixels::F64(scale(v, b, &f)),
    };
    rebuild(img, w, h, b, img.interpretation, pixels)
}

fn scale<T: Sample, U: Sample>(src: &[T], b: usize, f: &impl Fn(f64, f64) -> f64) -> Vec<U> {
    let mut out = Vec::with_capacity(src.len());
    for px in src.chunks_exact(b) {
        let a = px[b - 1].to_f64();
        out.extend(px[..b - 1].iter().map(|c| U::cast(f(c.to_f64(), a))));
        out.push(U::cast(a));
    }
    out
}
