//! resize, reduce, shrink and their one-axis forms.
use super::check::{fused, optional, or, required, run};
use super::{
    ReduceOptions, ReducehOptions, ReducevOptions, ResizeOptions, ShrinkOptions, ShrinkhOptions,
    ShrinkvOptions,
};
use crate::backend::resample as be;
use crate::error::Error;
use crate::{Result, VipsImage};

const MAX_SCALE: f64 = 1e7;
const MAX_SHRINK: f64 = 1e6;
const MAX_GAP: f64 = 1e6;

/// Resizes by `scale` on both axes (Lanczos3, gap 2).
pub fn resize(inp: &VipsImage, scale: f64) -> Result<VipsImage> {
    let d = ResizeOptions::default();
    resize_impl(inp, scale, scale, &d)
}

/// Resizes by `scale` horizontally and `resize_options.vscale` vertically. The reference
/// passes `vscale` literally, so its default 0.0 gives a one-pixel-high result (D2).
pub fn resize_with_opts(
    inp: &VipsImage,
    scale: f64,
    resize_options: &ResizeOptions,
) -> Result<VipsImage> {
    let vscale = optional(
        resize_options.vscale,
        0.0,
        MAX_SCALE,
        ResizeOptions::default().vscale,
    );
    resize_impl(inp, scale, vscale, resize_options)
}

fn resize_impl(inp: &VipsImage, scale: f64, vscale: f64, o: &ResizeOptions) -> Result<VipsImage> {
    required("resize", "scale", scale, 0.0, MAX_SCALE).map_err(or(Error::ResizeError))?;
    let gap = optional(o.gap, 0.0, MAX_GAP, ResizeOptions::default().gap);
    run(Error::ResizeError, |ex| {
        be::resize(inp.as_image(), scale, vscale, o.kernel, gap, ex)
    })
}

/// Reduces by `hshrink` × `vshrink` (factors ≥ 1 make it smaller).
pub fn reduce(inp: &VipsImage, hshrink: f64, vshrink: f64) -> Result<VipsImage> {
    reduce_with_opts(inp, hshrink, vshrink, &ReduceOptions::default())
}

/// [`reduce`] with a kernel and gap.
pub fn reduce_with_opts(
    inp: &VipsImage,
    hshrink: f64,
    vshrink: f64,
    reduce_options: &ReduceOptions,
) -> Result<VipsImage> {
    required("reduce", "hshrink", hshrink, 1.0, MAX_SHRINK).map_err(or(Error::ReduceError))?;
    required("reduce", "vshrink", vshrink, 1.0, MAX_SHRINK).map_err(or(Error::ReduceError))?;
    let gap = optional(
        reduce_options.gap,
        0.0,
        MAX_GAP,
        ReduceOptions::default().gap,
    );
    let k = reduce_options.kernel;
    fused(
        Error::ReduceError,
        inp,
        |src| be::reduce_rows(src, hshrink, vshrink, k, gap),
        |ex| be::reduce(inp.as_image(), hshrink, vshrink, k, gap, ex),
    )
}

/// Reduces horizontally by `hshrink`.
pub fn reduceh(inp: &VipsImage, hshrink: f64) -> Result<VipsImage> {
    reduceh_with_opts(inp, hshrink, &ReducehOptions::default())
}

/// [`reduceh`] with a kernel and gap.
pub fn reduceh_with_opts(
    inp: &VipsImage,
    hshrink: f64,
    reduceh_options: &ReducehOptions,
) -> Result<VipsImage> {
    required("reduceh", "hshrink", hshrink, 1.0, MAX_SHRINK).map_err(or(Error::ReducehError))?;
    let gap = optional(
        reduceh_options.gap,
        0.0,
        MAX_GAP,
        ReducehOptions::default().gap,
    );
    let k = reduceh_options.kernel;
    fused(
        Error::ReducehError,
        inp,
        |src| be::reduce_rows(src, hshrink, 1.0, k, gap),
        |ex| be::reduce(inp.as_image(), hshrink, 1.0, k, gap, ex),
    )
}

/// Reduces vertically by `vshrink`.
pub fn reducev(inp: &VipsImage, vshrink: f64) -> Result<VipsImage> {
    reducev_with_opts(inp, vshrink, &ReducevOptions::default())
}

/// [`reducev`] with a kernel and gap.
pub fn reducev_with_opts(
    inp: &VipsImage,
    vshrink: f64,
    reducev_options: &ReducevOptions,
) -> Result<VipsImage> {
    required("reducev", "vshrink", vshrink, 1.0, MAX_SHRINK).map_err(or(Error::ReducevError))?;
    let gap = optional(
        reducev_options.gap,
        0.0,
        MAX_GAP,
        ReducevOptions::default().gap,
    );
    let k = reducev_options.kernel;
    fused(
        Error::ReducevError,
        inp,
        |src| be::reduce_rows(src, 1.0, vshrink, k, gap),
        |ex| be::reduce(inp.as_image(), 1.0, vshrink, k, gap, ex),
    )
}

/// Box-shrinks by `hshrink` × `vshrink` (fractional factors add a Lanczos3 residual).
pub fn shrink(inp: &VipsImage, hshrink: f64, vshrink: f64) -> Result<VipsImage> {
    shrink_with_opts(inp, hshrink, vshrink, &ShrinkOptions::default())
}

/// [`shrink`], optionally rounding the output size up.
pub fn shrink_with_opts(
    inp: &VipsImage,
    hshrink: f64,
    vshrink: f64,
    shrink_options: &ShrinkOptions,
) -> Result<VipsImage> {
    required("shrink", "hshrink", hshrink, 1.0, MAX_SHRINK).map_err(or(Error::ShrinkError))?;
    required("shrink", "vshrink", vshrink, 1.0, MAX_SHRINK).map_err(or(Error::ShrinkError))?;
    let ceil = shrink_options.ceil;
    run(Error::ShrinkError, |ex| {
        be::shrink(inp.as_image(), hshrink, vshrink, ceil, ex)
    })
}

/// Box-shrinks horizontally by an integer factor.
pub fn shrinkh(inp: &VipsImage, hshrink: i32) -> Result<VipsImage> {
    shrinkh_with_opts(inp, hshrink, &ShrinkhOptions::default())
}

/// [`shrinkh`], optionally rounding the output size up.
pub fn shrinkh_with_opts(
    inp: &VipsImage,
    hshrink: i32,
    shrinkh_options: &ShrinkhOptions,
) -> Result<VipsImage> {
    required("shrinkh", "hshrink", hshrink, 1, 1_000_000).map_err(or(Error::ShrinkhError))?;
    let ceil = shrinkh_options.ceil;
    run(Error::ShrinkhError, |ex| {
        be::shrinkh(inp.as_image(), hshrink as u32, ceil, ex)
    })
}

/// Box-shrinks vertically by an integer factor.
pub fn shrinkv(inp: &VipsImage, vshrink: i32) -> Result<VipsImage> {
    shrinkv_with_opts(inp, vshrink, &ShrinkvOptions::default())
}

/// [`shrinkv`], optionally rounding the output size up.
pub fn shrinkv_with_opts(
    inp: &VipsImage,
    vshrink: i32,
    shrinkv_options: &ShrinkvOptions,
) -> Result<VipsImage> {
    required("shrinkv", "vshrink", vshrink, 1, 1_000_000).map_err(or(Error::ShrinkvError))?;
    let ceil = shrinkv_options.ceil;
    run(Error::ShrinkvError, |ex| {
        be::shrinkv(inp.as_image(), vshrink as u32, ceil, ex)
    })
}
