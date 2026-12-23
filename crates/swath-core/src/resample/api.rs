//! The public resampling operations: `reduce*`, `shrink*` and `resize`.
use crate::resample::axis::{
    reduce_axis, resize_axis, round_half_up, shrink_axis, AxisPlan, BoxSize,
};
use crate::resample::downscale::box_reduce;
use crate::resample::enlarge::mix_axes;
use crate::resample::kernel::Kernel;
use crate::resample::pipeline::{run, Plan2, Src};
use crate::resample::sample::Sample;
use crate::resample::table::Precision;
use crate::{Error, Executor, Image, Pixels};

/// Parameters of [`resize`]; every field is explicit (no defaults in production code).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resize {
    /// Horizontal scale (> 1 enlarges). `0` gives a 1-pixel axis, like the reference.
    pub scale: f64,
    /// Vertical scale. The reference uses `scale` when unset: pass `scale` for that.
    pub vscale: f64,
    /// Kernel; enlarging maps it as [`Kernel::for_upscale`] says.
    pub kernel: Kernel,
    /// Reducing gap: box-shrink by `floor((N/M)/gap)` first; `0` disables (reference default 2).
    pub gap: f64,
    /// Largest output, in pixels, this call may allocate.
    pub max_pixels: u64,
}

fn precision(img: &Image) -> Precision {
    match img.pixels() {
        Pixels::U8(_) => Precision::Uchar,
        Pixels::U16(_) => Precision::Ushort,
        Pixels::F32(_) => Precision::Float,
        Pixels::F64(_) => Precision::Double,
    }
}

/// Runs `plan` over `img`, whatever its format, keeping interpretation and metadata.
pub(crate) fn apply<E: Executor + ?Sized>(
    img: &Image,
    plan: &Plan2,
    exec: &E,
) -> Result<Image, Error> {
    fn typed<S: Sample, E: Executor + ?Sized>(
        img: &Image,
        plan: &Plan2,
        exec: &E,
    ) -> Result<Pixels, Error> {
        let px = S::slice(img.pixels()).ok_or_else(|| Error::new("resample", "format mismatch"))?;
        let src = Src {
            px,
            width: img.width() as usize,
            height: img.height() as usize,
            bands: img.bands() as usize,
        };
        Ok(S::wrap(run(&src, plan, exec)))
    }
    let pixels = match img.pixels() {
        Pixels::U8(_) => typed::<u8, E>(img, plan, exec)?,
        Pixels::U16(_) => typed::<u16, E>(img, plan, exec)?,
        Pixels::F32(_) => typed::<f32, E>(img, plan, exec)?,
        Pixels::F64(_) => typed::<f64, E>(img, plan, exec)?,
    };
    let (w, h) = (dim(plan.h.out_len)?, dim(plan.v.out_len)?);
    let mut out = Image::new(w, h, img.bands(), img.interpretation, pixels)?;
    out.meta = img.meta.clone();
    Ok(out)
}

fn dim(n: usize) -> Result<u32, Error> {
    u32::try_from(n).map_err(|_| Error::new("resample", "output too large"))
}

fn axes(img: &Image) -> (usize, usize) {
    (img.width() as usize, img.height() as usize)
}

/// Horizontal reduce by `hshrink >= 1` (03 §2).
pub fn reduceh<E: Executor + ?Sized>(
    img: &Image,
    hshrink: f64,
    kernel: Kernel,
    gap: f64,
    exec: &E,
) -> Result<Image, Error> {
    let (w, h) = axes(img);
    let plan = Plan2 {
        h: reduce_axis(w, hshrink, kernel, gap, precision(img))?,
        v: AxisPlan::identity(h),
    };
    apply(img, &plan, exec)
}

/// Vertical reduce by `vshrink >= 1` (03 §2).
pub fn reducev<E: Executor + ?Sized>(
    img: &Image,
    vshrink: f64,
    kernel: Kernel,
    gap: f64,
    exec: &E,
) -> Result<Image, Error> {
    let (w, h) = axes(img);
    let plan = Plan2 {
        h: AxisPlan::identity(w),
        v: reduce_axis(h, vshrink, kernel, gap, precision(img))?,
    };
    apply(img, &plan, exec)
}

/// Reduce both axes: vertical pass first, rounding to the format between passes (03 §2).
pub fn reduce<E: Executor + ?Sized>(
    img: &Image,
    hshrink: f64,
    vshrink: f64,
    kernel: Kernel,
    gap: f64,
    exec: &E,
) -> Result<Image, Error> {
    let (w, h) = axes(img);
    let p = precision(img);
    let plan = Plan2 {
        h: reduce_axis(w, hshrink, kernel, gap, p)?,
        v: reduce_axis(h, vshrink, kernel, gap, p)?,
    };
    apply(img, &plan, exec)
}

fn int_size(ceil: bool) -> BoxSize {
    if ceil {
        BoxSize::Ceil
    } else {
        BoxSize::Round
    }
}

/// Horizontal box shrink by an integer factor; `ceil` keeps a padded partial last block.
pub fn shrinkh<E: Executor + ?Sized>(
    img: &Image,
    hshrink: u32,
    ceil: bool,
    exec: &E,
) -> Result<Image, Error> {
    let (w, h) = axes(img);
    let plan = Plan2 {
        h: shrink_axis(w, hshrink as usize, int_size(ceil))?,
        v: AxisPlan::identity(h),
    };
    apply(img, &plan, exec)
}

/// Vertical box shrink by an integer factor.
pub fn shrinkv<E: Executor + ?Sized>(
    img: &Image,
    vshrink: u32,
    ceil: bool,
    exec: &E,
) -> Result<Image, Error> {
    let (w, h) = axes(img);
    let plan = Plan2 {
        h: AxisPlan::identity(w),
        v: shrink_axis(h, vshrink as usize, int_size(ceil))?,
    };
    apply(img, &plan, exec)
}

/// Box shrink of both axes (vertical, then horizontal). A fractional factor box-shrinks by its
/// integer part and reduces the rest with lanczos3 (03 §4); then every box keeps a padded
/// partial block, a reduced axis has `round(N / s)` samples, and the vertical axis is finished
/// before the horizontal one starts (black-box: `shrink 4 1.5` equals `reducev 1.5` then
/// `shrinkh 4 --ceil` exactly; 53 px by (4, 1.5) → 14 × 27, by 2.5 → 21).
pub fn shrink<E: Executor + ?Sized>(
    img: &Image,
    hshrink: f64,
    vshrink: f64,
    ceil: bool,
    exec: &E,
) -> Result<Image, Error> {
    let int = |s: f64| -> Result<usize, Error> {
        if !s.is_finite() || s < 1.0 {
            return Err(Error::new("shrink", "shrink factors should be >= 1"));
        }
        Ok(libm::floor(s) as usize)
    };
    let (kh, kv) = (int(hshrink)?, int(vshrink)?);
    let (w, h) = axes(img);
    let fractional = hshrink != kh as f64 || vshrink != kv as f64;
    let size = if ceil || fractional {
        BoxSize::Ceil
    } else {
        BoxSize::Round
    };
    let axis = |n: usize, s: f64, k: usize| -> Result<AxisPlan, Error> {
        if s == k as f64 {
            return shrink_axis(n, k, size);
        }
        let m = (round_half_up(n as f64 / s) as usize).max(1);
        box_reduce(n, m, s, k, Kernel::Lanczos3, precision(img).phase())
    };
    if !fractional {
        return apply(
            img,
            &Plan2 {
                h: axis(w, hshrink, kh)?,
                v: axis(h, vshrink, kv)?,
            },
            exec,
        );
    }
    let tall = apply(
        img,
        &Plan2 {
            h: AxisPlan::identity(w),
            v: axis(h, vshrink, kv)?,
        },
        exec,
    )?;
    apply(
        &tall,
        &Plan2 {
            h: axis(w, hshrink, kh)?,
            v: AxisPlan::identity(tall.height() as usize),
        },
        exec,
    )
}

/// `resize`: box shrink then reduce when shrinking, interpolation when enlarging, each axis on
/// its own (03 §1, §3, §6). Does not premultiply alpha (03 §8).
pub fn resize<E: Executor + ?Sized>(img: &Image, opts: &Resize, exec: &E) -> Result<Image, Error> {
    let (w, h) = axes(img);
    let p = precision(img);
    let mut plan = Plan2 {
        h: resize_axis(w, opts.scale, opts.kernel, opts.gap, p)?,
        v: resize_axis(h, opts.vscale, opts.kernel, opts.gap, p)?,
    };
    mix_axes(
        &mut plan.h,
        &mut plan.v,
        (opts.scale, opts.vscale),
        opts.kernel,
        p,
    )?;
    let pixels = plan.h.out_len as u64 * plan.v.out_len as u64;
    if pixels > opts.max_pixels {
        return Err(Error::new("resize", "output exceeds the pixel limit"));
    }
    apply(img, &plan, exec)
}
