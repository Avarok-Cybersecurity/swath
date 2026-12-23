//! Pixel and colour adapters to `swath_core::ops` and `swath_core::colour`.
use swath_core::ops as core;
use swath_core::{BandFormat, Error, Executor, Image, Interpretation};

/// `colourspace` from `src` to `dst`.
pub(crate) fn colourspace(
    img: &Image,
    src: Interpretation,
    dst: Interpretation,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    swath_core::colour::colourspace(img, dst, src, ex)
}

/// The `max_alpha` the reference uses when the caller gives none.
pub(crate) fn default_max_alpha(img: &Image) -> f64 {
    core::default_max_alpha(img.interpretation)
}

/// `flatten`; an empty background means black, as in the reference (docs/spec/01c).
pub(crate) fn flatten(img: &Image, background: &[f64], max_alpha: f64) -> Result<Image, Error> {
    let black = [0.0];
    core::flatten(
        img,
        if background.is_empty() {
            &black
        } else {
            background
        },
        max_alpha,
    )
}

/// `invert`.
pub(crate) fn invert(img: &Image) -> Result<Image, Error> {
    core::invert(img)
}

/// `linear`.
pub(crate) fn linear(img: &Image, a: &[f64], b: &[f64], uchar: bool) -> Result<Image, Error> {
    core::linear(img, a, b, uchar)
}

/// `cast`.
pub(crate) fn cast(img: &Image, format: BandFormat, shift: bool) -> Result<Image, Error> {
    core::cast(img, format, shift)
}

/// `premultiply`.
pub(crate) fn premultiply(img: &Image, max_alpha: f64) -> Result<Image, Error> {
    core::premultiply(img, max_alpha)
}

/// `unpremultiply` (alpha is always the last band in swath).
pub(crate) fn unpremultiply(img: &Image, max_alpha: f64) -> Result<Image, Error> {
    core::unpremultiply(img, max_alpha)
}
