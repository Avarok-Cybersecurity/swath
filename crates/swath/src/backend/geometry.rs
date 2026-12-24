//! Geometry adapters to `swath_core::ops` (memory-bound copies, run on the calling thread).
use std::sync::Arc;

use swath_core::ops as core;
use swath_core::strip::{self, RowSource};
use swath_core::{Error, Image};

use super::enums::{angle, angle_back, compass, direction, extend, interesting};
use crate::ops::check::Fused;
use crate::ops::{Angle, Angle45, CompassDirection, Direction, Extend, Interesting};

/// `extract_area`.
pub(crate) fn extract_area(
    img: &Image,
    left: i32,
    top: i32,
    w: i32,
    h: i32,
) -> Result<Image, Error> {
    core::extract_area(img, left, top, w, h)
}

/// `extract_area` as rows: a window of `src`, read in place.
pub(crate) fn extract_rows(src: Arc<dyn RowSource>, l: i32, t: i32, w: i32, h: i32) -> Fused {
    let dims = (src.width(), src.height());
    let window = core::check_window(dims, (l, t, w, h), "extract_area")?;
    Ok(Some(strip::crop(src, window)))
}

/// `smartcrop`. `premultiplied` does not change the choice of window in swath.
pub(crate) fn smartcrop(img: &Image, w: i32, h: i32, i: Interesting) -> Result<Image, Error> {
    Ok(core::smartcrop(img, w, h, interesting(i))?.image)
}

/// `embed`.
pub(crate) fn embed(
    img: &Image,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    e: Extend,
    bg: &[f64],
) -> Result<Image, Error> {
    core::embed(img, x, y, w, h, extend(e), bg)
}

/// `gravity`.
pub(crate) fn gravity(
    img: &Image,
    d: CompassDirection,
    w: i32,
    h: i32,
    e: Extend,
    bg: &[f64],
) -> Result<Image, Error> {
    core::gravity(img, compass(d), w, h, extend(e), bg)
}

/// `flip`.
pub(crate) fn flip(img: &Image, d: Direction) -> Result<Image, Error> {
    core::flip(img, direction(d))
}

/// `rot`.
pub(crate) fn rot(img: &Image, a: Angle) -> Result<Image, Error> {
    core::rot(img, angle(a))
}

/// `rot45` by `a`: repeated 45° turns (`D0` returns the input).
pub(crate) fn rot45(img: &Image, a: Angle45) -> Result<Image, Error> {
    let mut out = img.clone();
    for _ in 0..a as u32 {
        out = core::rot45(&out)?;
    }
    Ok(out)
}

/// `autorot`: the upright image, the rotation applied and whether it was mirrored.
pub(crate) fn autorot(img: &Image) -> Result<(Image, Angle, bool), Error> {
    let r = core::autorot(img)?;
    Ok((r.image, angle_back(r.angle), r.flip))
}
