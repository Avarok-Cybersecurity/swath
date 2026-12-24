//! extract_area, smartcrop, embed, gravity, flip, rot, rot45, autorot.
use super::check::{fused, or, required, run};
use super::{
    Angle, AutorotOptions, CompassDirection, Direction, EmbedOptions, GravityOptions, Rot45Options,
    SmartcropOptions,
};
use crate::backend::geometry as be;
use crate::error::Error;
use crate::{Result, VipsImage};

const E8: i32 = 100_000_000;
const E9: i32 = 1_000_000_000;

/// Cuts out `width × height` pixels at (`left`, `top`); the area must lie inside the image.
pub fn extract_area(
    input: &VipsImage,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
) -> Result<VipsImage> {
    let e = Error::ExtractAreaError;
    required("extract_area", "left", left, -E8, E8).map_err(or(e))?;
    required("extract_area", "top", top, -E8, E8).map_err(or(e))?;
    required("extract_area", "width", width, 1, E8).map_err(or(e))?;
    required("extract_area", "height", height, 1, E8).map_err(or(e))?;
    fused(
        e,
        input,
        |src| be::extract_rows(src, left, top, width, height),
        |_| be::extract_area(input.as_image(), left, top, width, height),
    )
}

/// Cuts out the most interesting `width × height` window (attention by default).
pub fn smartcrop(input: &VipsImage, width: i32, height: i32) -> Result<VipsImage> {
    smartcrop_with_opts(input, width, height, &SmartcropOptions::default())
}

/// [`smartcrop`] with a strategy. `attention_x/y` are outputs in libvips; the reference crate
/// takes the struct by shared reference, so they are not written back here either.
/// `premultiplied` does not change the window swath picks.
pub fn smartcrop_with_opts(
    input: &VipsImage,
    width: i32,
    height: i32,
    smartcrop_options: &SmartcropOptions,
) -> Result<VipsImage> {
    let e = Error::SmartcropError;
    required("smartcrop", "width", width, 1, E8).map_err(or(e))?;
    required("smartcrop", "height", height, 1, E8).map_err(or(e))?;
    let o = smartcrop_options;
    run(e, |_| {
        be::smartcrop(input.as_image(), width, height, o.interesting)
    })
}

/// Places the image at (`x`, `y`) in a `width × height` canvas of black.
pub fn embed(inp: &VipsImage, x: i32, y: i32, width: i32, height: i32) -> Result<VipsImage> {
    embed_with_opts(inp, x, y, width, height, &EmbedOptions::default())
}

/// [`embed`] with an extend mode and background.
pub fn embed_with_opts(
    inp: &VipsImage,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    embed_options: &EmbedOptions,
) -> Result<VipsImage> {
    let e = Error::EmbedError;
    required("embed", "x", x, -E9, E9).map_err(or(e))?;
    required("embed", "y", y, -E9, E9).map_err(or(e))?;
    required("embed", "width", width, 1, E9).map_err(or(e))?;
    required("embed", "height", height, 1, E9).map_err(or(e))?;
    let o = embed_options;
    run(e, |_| {
        be::embed(inp.as_image(), x, y, width, height, o.extend, &o.background)
    })
}

/// Places the image in a `width × height` canvas at the compass position `direction`.
pub fn gravity(
    inp: &VipsImage,
    direction: CompassDirection,
    width: i32,
    height: i32,
) -> Result<VipsImage> {
    gravity_with_opts(inp, direction, width, height, &GravityOptions::default())
}

/// [`gravity`] with an extend mode and background.
pub fn gravity_with_opts(
    inp: &VipsImage,
    direction: CompassDirection,
    width: i32,
    height: i32,
    gravity_options: &GravityOptions,
) -> Result<VipsImage> {
    let e = Error::GravityError;
    required("gravity", "width", width, 1, E9).map_err(or(e))?;
    required("gravity", "height", height, 1, E9).map_err(or(e))?;
    let o = gravity_options;
    run(e, |_| {
        be::gravity(
            inp.as_image(),
            direction,
            width,
            height,
            o.extend,
            &o.background,
        )
    })
}

/// Mirrors left-right (`Horizontal`) or top-bottom (`Vertical`).
pub fn flip(inp: &VipsImage, direction: Direction) -> Result<VipsImage> {
    run(Error::FlipError, |_| be::flip(inp.as_image(), direction))
}

/// Rotates clockwise by a right angle.
pub fn rot(inp: &VipsImage, angle: Angle) -> Result<VipsImage> {
    run(Error::RotError, |_| be::rot(inp.as_image(), angle))
}

/// Rotates an odd-sized square image by 45° clockwise.
pub fn rot45(inp: &VipsImage) -> Result<VipsImage> {
    rot45_with_opts(inp, &Rot45Options::default())
}

/// [`rot45`] by a multiple of 45°.
pub fn rot45_with_opts(inp: &VipsImage, rot45_options: &Rot45Options) -> Result<VipsImage> {
    run(Error::Rot45Error, |_| {
        be::rot45(inp.as_image(), rot45_options.angle)
    })
}

/// Applies the EXIF orientation and sets it to 1.
pub fn autorot(inp: &VipsImage) -> Result<VipsImage> {
    autorot_with_opts(inp, &AutorotOptions::default())
}

/// [`autorot`]. The struct's fields are outputs in libvips; the reference crate takes it by
/// shared reference, so nothing is written back.
pub fn autorot_with_opts(inp: &VipsImage, autorot_options: &AutorotOptions) -> Result<VipsImage> {
    let _ = autorot_options;
    run(Error::AutorotError, |_| {
        be::autorot(inp.as_image()).map(|(image, _, _)| image)
    })
}
