//! `rot45`: rotates an odd square image by 45° clockwise by turning each concentric ring.
use alloc::vec::Vec;

use crate::ops::sample::{dims, map_pixels, rebuild};
use crate::{Error, Image};

/// Rotates by 45° clockwise: the ring at distance r from the centre (8r pixels) turns by r
/// positions, as the reference does (measured: 3×3 `[[1,2,3],[4,5,6],[7,8,9]]` →
/// `[[4,1,2],[7,5,3],[8,9,6]]`). Fails with `rot45: images must be odd and square` otherwise.
pub fn rot45(img: &Image) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    if w != h || w % 2 == 0 {
        return Err(Error::new("rot45", "images must be odd and square"));
    }
    let pixels = map_pixels!(img.pixels(), |v| turn_rings(v, w, b));
    rebuild(img, w, h, b, img.interpretation, pixels)
}

fn turn_rings<T: Copy>(src: &[T], n: usize, b: usize) -> Vec<T> {
    let mut out = src.to_vec();
    let c = n / 2;
    for r in 1..=c {
        let ring = ring_positions(c, r);
        let len = ring.len();
        for (i, &(x, y)) in ring.iter().enumerate() {
            let (sx, sy) = ring[(i + len - r) % len];
            let (d, s) = ((y * n + x) * b, (sy * n + sx) * b);
            out[d..d + b].copy_from_slice(&src[s..s + b]);
        }
    }
    out
}

/// The 8r positions of ring `r` around centre (c, c), clockwise from the top-left corner.
fn ring_positions(c: usize, r: usize) -> Vec<(usize, usize)> {
    let (lo, hi) = (c - r, c + r);
    let mut ring = Vec::with_capacity(8 * r);
    ring.extend((lo..hi).map(|x| (x, lo)));
    ring.extend((lo..hi).map(|y| (hi, y)));
    ring.extend((lo + 1..=hi).rev().map(|x| (x, hi)));
    ring.extend((lo + 1..=hi).rev().map(|y| (lo, y)));
    ring
}
