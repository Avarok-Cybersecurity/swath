//! Helpers of the 03b table tests: input A of docs/spec/03b-resize-tables.md and first rows.
use swath_core::resample::{resize, Kernel, Resize};
use swath_core::{BandFormat, Image, Sequential};

use super::{image_of, samples};

pub fn input_a(format: BandFormat) -> Image {
    let row = [0.0, 64.0, 128.0, 255.0];
    let v: Vec<f64> = (0..4).flat_map(|_| row).collect();
    image_of(4, 4, 1, format, &v)
}

pub fn first_row(img: &Image, scale: f64, kernel: Kernel) -> Vec<f64> {
    let opts = Resize {
        scale,
        vscale: scale,
        kernel,
        gap: 2.0,
        max_pixels: 1 << 20,
    };
    let out = resize(img, &opts, &Sequential).unwrap();
    samples(&out)[..out.width() as usize].to_vec()
}

pub fn close(got: &[f64], want: &[f64], tol: f64) -> bool {
    got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() <= tol)
}
