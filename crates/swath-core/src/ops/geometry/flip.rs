//! `flip` and `rot` (clockwise multiples of 90°).
use alloc::vec::Vec;

use crate::ops::sample::{dims, map_pixels, rebuild};
use crate::ops::{Angle, Direction};
use crate::{Error, Image};

/// Mirrors the image left-right (`Horizontal`) or top-bottom (`Vertical`).
pub fn flip(img: &Image, direction: Direction) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    let pixels = match direction {
        Direction::Horizontal => map_pixels!(img.pixels(), |v| mirror_rows(v, w, b)),
        Direction::Vertical => map_pixels!(img.pixels(), |v| reverse_rows(v, w * b)),
    };
    rebuild(img, w, h, b, img.interpretation, pixels)
}

/// Rotates clockwise by `angle`. `D90` maps `[[1,2,3],[4,5,6]]` to `[[4,1],[5,2],[6,3]]`.
pub fn rot(img: &Image, angle: Angle) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    match angle {
        Angle::D0 => Ok(img.clone()),
        Angle::D180 => {
            let pixels = map_pixels!(img.pixels(), |v| reverse_pixels(v, b));
            rebuild(img, w, h, b, img.interpretation, pixels)
        }
        Angle::D90 => {
            let pixels = map_pixels!(img.pixels(), |v| quarter(v, w, h, b, true));
            rebuild(img, h, w, b, img.interpretation, pixels)
        }
        Angle::D270 => {
            let pixels = map_pixels!(img.pixels(), |v| quarter(v, w, h, b, false));
            rebuild(img, h, w, b, img.interpretation, pixels)
        }
    }
}

fn mirror_rows<T: Copy>(src: &[T], w: usize, b: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(src.len());
    for row in src.chunks_exact(w * b) {
        for px in row.chunks_exact(b).rev() {
            out.extend_from_slice(px);
        }
    }
    out
}

fn reverse_rows<T: Copy>(src: &[T], row_len: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(src.len());
    for row in src.chunks_exact(row_len).rev() {
        out.extend_from_slice(row);
    }
    out
}

fn reverse_pixels<T: Copy>(src: &[T], b: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(src.len());
    for px in src.chunks_exact(b).rev() {
        out.extend_from_slice(px);
    }
    out
}

/// Output is `h` wide and `w` tall. Clockwise: out(x, y) = in(y, h − 1 − x);
/// anticlockwise: out(x, y) = in(w − 1 − y, x).
fn quarter<T: Copy>(src: &[T], w: usize, h: usize, b: usize, clockwise: bool) -> Vec<T> {
    let mut out = Vec::with_capacity(src.len());
    for y in 0..w {
        for x in 0..h {
            let (sx, sy) = if clockwise {
                (y, h - 1 - x)
            } else {
                (w - 1 - y, x)
            };
            let at = (sy * w + sx) * b;
            out.extend_from_slice(&src[at..at + b]);
        }
    }
    out
}
