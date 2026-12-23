//! Random test images and their comparison, for the black-box checks against `vips`.
use swath_core::{Image, Interpretation as I, Pixels};

use super::{noise, samples};

pub fn u8_image(w: u32, h: u32, b: u32, it: I, seed: u64) -> Image {
    Image::new(w, h, b, it, Pixels::U8(noise((w * h * b) as usize, seed))).unwrap()
}

/// (largest |difference|, number of differing samples); panics on a shape or format change.
pub fn diff(a: &Image, b: &Image) -> (f64, usize) {
    assert_eq!(
        (a.width(), a.height(), a.bands(), a.format()),
        (b.width(), b.height(), b.bands(), b.format())
    );
    let (x, y) = (samples(a), samples(b));
    x.iter().zip(&y).fold((0.0, 0), |(m, n), (p, q)| {
        let d = (p - q).abs();
        (m.max(d), n + usize::from(d > 1e-3 * q.abs().max(1.0)))
    })
}
