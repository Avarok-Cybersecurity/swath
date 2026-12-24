//! `extract_area` (and the CLI's `crop`, which is the same operation).
use alloc::vec::Vec;

use crate::ops::sample::{dims, map_pixels, rebuild};
use crate::{Error, Image};

/// Cuts the `width × height` window whose top-left corner is (`left`, `top`).
///
/// Fails with `extract_area: parameter width not set` (or `height`) when a size is below 1, and
/// with `extract_area: bad extract area` when the window does not lie inside the image.
pub fn extract_area(
    img: &Image,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
) -> Result<Image, Error> {
    window(img, left, top, width, height, "extract_area")
}

/// `extract_area` reporting errors under `domain` (smartcrop shares the checks).
pub(crate) fn window(
    img: &Image,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    domain: &'static str,
) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    let (l, t, ow, oh) = check_window((w, h), (left, top, width, height), domain)?;
    let pixels = map_pixels!(img.pixels(), |v| crop(v, w * b, l * b, t, ow * b, oh));
    rebuild(img, ow, oh, b, img.interpretation, pixels)
}

/// The checks of `extract_area` on a `w × h` image: the window as (left, top, width, height).
pub fn check_window(
    (w, h): (usize, usize),
    (left, top, width, height): (i32, i32, i32, i32),
    domain: &'static str,
) -> Result<(usize, usize, usize, usize), Error> {
    if width < 1 {
        return Err(Error::new(domain, "parameter width not set"));
    }
    if height < 1 {
        return Err(Error::new(domain, "parameter height not set"));
    }
    let inside = left >= 0
        && top >= 0
        && left as i64 + width as i64 <= w as i64
        && top as i64 + height as i64 <= h as i64;
    if !inside {
        return Err(Error::new(domain, "bad extract area"));
    }
    Ok((left as usize, top as usize, width as usize, height as usize))
}

fn crop<T: Copy>(
    src: &[T],
    row_len: usize,
    x0: usize,
    y0: usize,
    len: usize,
    rows: usize,
) -> Vec<T> {
    let mut out = Vec::with_capacity(len * rows);
    for row in src.chunks_exact(row_len).skip(y0).take(rows) {
        out.extend_from_slice(&row[x0..x0 + len]);
    }
    out
}
