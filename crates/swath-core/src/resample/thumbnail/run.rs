//! Executing a [`ThumbnailPlan`] on decoded pixels: premultiply alpha, resize with the
//! thumbnail's residual kernel, unpremultiply, crop (02 §3, §5).
use alloc::vec::Vec;

use super::plan::{Rect, ThumbnailPlan};
use crate::resample::api::{resize, Resize};
use crate::resample::kernel::Kernel;
use crate::{Error, Executor, Image, Interpretation, Pixels};

/// The residual resize of `thumbnail` is lanczos3 with gap 2 (02 §3). These are the reference's
/// fixed choices for this operation, not caller defaults.
const THUMBNAIL_KERNEL: Kernel = Kernel::Lanczos3;
const THUMBNAIL_GAP: f64 = 2.0;

/// True when `thumbnail` premultiplies alpha around the resize: whenever the image has an
/// alpha band (02 §5). Plain `resize` never does (03 §8).
pub fn needs_premultiply(img: &Image) -> bool {
    img.has_alpha()
}

fn alpha_max(img: &Image) -> f64 {
    match (img.pixels(), img.interpretation) {
        (Pixels::U16(_), _) | (_, Interpretation::Rgb16 | Interpretation::Grey16) => 65535.0,
        (Pixels::F32(_) | Pixels::F64(_), Interpretation::Scrgb) => 1.0,
        _ => 255.0,
    }
}

fn as_f32(img: &Image) -> Vec<f32> {
    match img.pixels() {
        Pixels::U8(v) => v.iter().map(|&x| x as f32).collect(),
        Pixels::U16(v) => v.iter().map(|&x| x as f32).collect(),
        Pixels::F32(v) => v.clone(),
        Pixels::F64(v) => v.iter().map(|&x| x as f32).collect(),
    }
}

/// Multiplies colour bands by `alpha / max` in float; the alpha band is kept.
fn premultiply(img: &Image, max: f64) -> Result<Image, Error> {
    let bands = img.bands() as usize;
    let mut v = as_f32(img);
    for px in v.chunks_exact_mut(bands) {
        let a = px[bands - 1] as f64 / max;
        for c in &mut px[..bands - 1] {
            *c = (*c as f64 * a) as f32;
        }
    }
    let mut out = Image::new(
        img.width(),
        img.height(),
        img.bands(),
        img.interpretation,
        Pixels::F32(v),
    )?;
    out.meta = img.meta.clone();
    Ok(out)
}

/// Divides colour bands by `alpha / max` (alpha 0 leaves 0) and returns to `like`'s format,
/// rounding to nearest and clamping for integer formats.
fn unpremultiply(img: &Image, max: f64, like: &Image) -> Result<Image, Error> {
    let bands = img.bands() as usize;
    let Pixels::F32(src) = img.pixels() else {
        return Err(Error::new("unpremultiply", "expected float"));
    };
    let mut v: Vec<f64> = src.iter().map(|&x| x as f64).collect();
    for px in v.chunks_exact_mut(bands) {
        let a = px[bands - 1];
        for c in &mut px[..bands - 1] {
            *c = if a == 0.0 { 0.0 } else { *c * max / a };
        }
    }
    let round = |x: f64, hi: f64| libm::floor(x + 0.5).clamp(0.0, hi);
    let pixels = match like.pixels() {
        Pixels::U8(_) => Pixels::U8(v.iter().map(|&x| round(x, 255.0) as u8).collect()),
        Pixels::U16(_) => Pixels::U16(v.iter().map(|&x| round(x, 65535.0) as u16).collect()),
        Pixels::F32(_) => Pixels::F32(v.iter().map(|&x| x as f32).collect()),
        Pixels::F64(_) => Pixels::F64(v),
    };
    let mut out = Image::new(
        img.width(),
        img.height(),
        img.bands(),
        like.interpretation,
        pixels,
    )?;
    out.meta = img.meta.clone();
    Ok(out)
}

/// The resize step of a thumbnail: `img` must be the loaded image (`plan.loaded`). Alpha is
/// premultiplied around the resize when [`needs_premultiply`] says so.
pub fn thumbnail_resize<E: Executor + ?Sized>(
    img: &Image,
    plan: &ThumbnailPlan,
    max_pixels: u64,
    exec: &E,
) -> Result<Image, Error> {
    if (img.width(), img.height()) != plan.loaded {
        return Err(Error::new(
            "thumbnail",
            "image is not the planned loaded size",
        ));
    }
    let opts = Resize {
        scale: plan.hscale,
        vscale: plan.vscale,
        kernel: THUMBNAIL_KERNEL,
        gap: THUMBNAIL_GAP,
        max_pixels,
    };
    let out = if needs_premultiply(img) {
        let max = alpha_max(img);
        unpremultiply(&resize(&premultiply(img, max)?, &opts, exec)?, max, img)?
    } else {
        resize(img, &opts, exec)?
    };
    if (out.width(), out.height()) != plan.resized {
        return Err(Error::new(
            "thumbnail",
            "resize did not reach the planned size",
        ));
    }
    Ok(out)
}

/// Copies the window `r` out of `img` (the crop of 02 §2).
pub fn extract(img: &Image, r: Rect) -> Result<Image, Error> {
    let fits = |o: u32, l: u32, n: u32| l >= 1 && o.checked_add(l).is_some_and(|e| e <= n);
    if !fits(r.left, r.width, img.width()) || !fits(r.top, r.height, img.height()) {
        return Err(Error::new("extract_area", "bad extract area"));
    }
    let bands = img.bands() as usize;
    let (row, x0, w) = (
        img.row_len(),
        r.left as usize * bands,
        r.width as usize * bands,
    );
    let rows = r.top as usize..(r.top + r.height) as usize;
    fn cut<T: Copy>(
        v: &[T],
        rows: core::ops::Range<usize>,
        row: usize,
        x0: usize,
        w: usize,
    ) -> Vec<T> {
        rows.flat_map(|y| v[y * row + x0..y * row + x0 + w].iter().copied())
            .collect()
    }
    let pixels = match img.pixels() {
        Pixels::U8(v) => Pixels::U8(cut(v, rows, row, x0, w)),
        Pixels::U16(v) => Pixels::U16(cut(v, rows, row, x0, w)),
        Pixels::F32(v) => Pixels::F32(cut(v, rows, row, x0, w)),
        Pixels::F64(v) => Pixels::F64(cut(v, rows, row, x0, w)),
    };
    let mut out = Image::new(r.width, r.height, img.bands(), img.interpretation, pixels)?;
    out.meta = img.meta.clone();
    Ok(out)
}

/// `thumbnail_image` on decoded pixels without orientation work: resize, then crop. A plan
/// that needs rotating (`plan.rotate != 1`) is refused; rotate with the ops crate between
/// [`thumbnail_resize`] and [`extract`] instead.
pub fn thumbnail_image<E: Executor + ?Sized>(
    img: &Image,
    plan: &ThumbnailPlan,
    max_pixels: u64,
    exec: &E,
) -> Result<Image, Error> {
    if plan.rotate != 1 {
        return Err(Error::new(
            "thumbnail",
            "plan needs a rotation; use thumbnail_resize and autorot",
        ));
    }
    let resized = thumbnail_resize(img, plan, max_pixels, exec)?;
    match plan.crop {
        Some(r) => extract(&resized, r),
        None => Ok(resized),
    }
}
