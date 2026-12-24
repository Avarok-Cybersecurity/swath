//! Resampling adapters to `swath_core::resample`.
use std::sync::Arc;

use swath_core::resample::{self as core, Kernel as CoreKernel, ReduceRows};
use swath_core::strip::RowSource;
use swath_core::{Error, Executor, Image};

use crate::ops::check::Fused;
use crate::ops::Kernel;

/// Largest output, in pixels, the facade lets one operation allocate (`2^32`): far above any
/// real image, low enough that a mistaken scale fails instead of exhausting memory.
pub(crate) const PIXEL_LIMIT: u64 = 1 << 32;

pub(crate) fn kernel(k: Kernel) -> CoreKernel {
    match k {
        Kernel::Nearest => CoreKernel::Nearest,
        Kernel::Linear => CoreKernel::Linear,
        Kernel::Cubic => CoreKernel::Cubic,
        Kernel::Mitchell => CoreKernel::Mitchell,
        Kernel::Lanczos2 => CoreKernel::Lanczos2,
        Kernel::Lanczos3 => CoreKernel::Lanczos3,
        Kernel::Mks2013 => CoreKernel::Mks2013,
        Kernel::Mks2021 => CoreKernel::Mks2021,
    }
}

/// `resize` with explicit per-axis scales.
pub(crate) fn resize(
    img: &Image,
    hscale: f64,
    vscale: f64,
    k: Kernel,
    gap: f64,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    let opts = core::Resize {
        scale: hscale,
        vscale,
        kernel: kernel(k),
        gap,
        max_pixels: PIXEL_LIMIT,
    };
    core::resize(img, &opts, ex)
}

/// `reduce` (and `reduceh` / `reducev`, where the other factor is 1).
pub(crate) fn reduce(
    img: &Image,
    hshrink: f64,
    vshrink: f64,
    k: Kernel,
    gap: f64,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    match (hshrink == 1.0, vshrink == 1.0) {
        (false, true) => core::reduceh(img, hshrink, kernel(k), gap, ex),
        (true, false) => core::reducev(img, vshrink, kernel(k), gap, ex),
        _ => core::reduce(img, hshrink, vshrink, kernel(k), gap, ex),
    }
}

/// [`reduce`] as rows, where the strip kernel takes the plan.
pub(crate) fn reduce_rows(
    src: Arc<dyn RowSource>,
    hshrink: f64,
    vshrink: f64,
    k: Kernel,
    gap: f64,
) -> Fused {
    let rows = match (hshrink == 1.0, vshrink == 1.0) {
        (false, true) => ReduceRows::new_h(src, hshrink, kernel(k), gap)?,
        (true, false) => None,
        _ => ReduceRows::new(src, (hshrink, vshrink), kernel(k), gap)?,
    };
    Ok(rows.map(|r| Arc::new(r) as Arc<dyn RowSource>))
}

/// `shrink`.
pub(crate) fn shrink(
    img: &Image,
    hshrink: f64,
    vshrink: f64,
    ceil: bool,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    core::shrink(img, hshrink, vshrink, ceil, ex)
}

/// `shrinkh`.
pub(crate) fn shrinkh(
    img: &Image,
    hshrink: u32,
    ceil: bool,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    core::shrinkh(img, hshrink, ceil, ex)
}

/// `shrinkv`.
pub(crate) fn shrinkv(
    img: &Image,
    vshrink: u32,
    ceil: bool,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    core::shrinkv(img, vshrink, ceil, ex)
}
