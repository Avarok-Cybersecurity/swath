//! The thumbnail pipeline (docs/spec/02): read the header, plan (swath-core), decode with JPEG
//! shrink-on-load, convert to the processing space, resize with alpha premultiplied, rotate,
//! crop, and convert to 8-bit sRGB / b-w.
use std::borrow::Cow;

use swath_core::resample::thumbnail::{self as plan, Crop, ThumbnailPlan, ThumbnailRequest};
use swath_core::{BandFormat, Error, Executor, Image, Interpretation};

use super::codecs;
use super::resample::PIXEL_LIMIT;
use super::{geometry, pixels};
use crate::foreign::{Format, Load};
use crate::ops::{FailOn, Interesting, Size};

/// JPEG DCT-domain scale factors.
const JPEG_SHRINKS: [u32; 4] = [1, 2, 4, 8];

/// What to thumbnail.
pub(crate) enum Source<'a> {
    /// Encoded bytes with the loader settings the caller asked for.
    Encoded(Format, &'a [u8], &'a Load),
    /// Pixels already decoded (`thumbnail_image`).
    Decoded(&'a Image),
}

/// Thumbnail settings, validated.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Thumb {
    pub width: i32,
    pub height: i32,
    pub size: Size,
    pub no_rotate: bool,
    pub crop: Interesting,
    pub linear: bool,
    pub fail_on: FailOn,
}

fn size(s: Size) -> plan::Size {
    match s {
        Size::Both => plan::Size::Both,
        Size::Up => plan::Size::Up,
        Size::Down => plan::Size::Down,
        Size::Force => plan::Size::Force,
    }
}

/// The crop the planner gets. Entropy, attention and all fill the box like centre; the window
/// is then chosen by `smartcrop`.
fn crop(c: Interesting) -> Crop {
    match c {
        Interesting::None => Crop::None,
        Interesting::Low => Crop::Low,
        Interesting::High => Crop::High,
        _ => Crop::Centre,
    }
}

fn request(
    t: &Thumb,
    w: u32,
    h: u32,
    orientation: Option<u8>,
    shrinks: &'static [u32],
) -> ThumbnailRequest<'static> {
    ThumbnailRequest {
        width: w,
        height: h,
        orientation,
        no_rotate: t.no_rotate,
        box_width: t.width as u32,
        box_height: Some(t.height as u32),
        size: size(t.size),
        crop: crop(t.crop),
        load_shrinks: shrinks,
        linear: t.linear,
    }
}

/// Decodes the source at the planned scale and returns it with the plan.
fn load<'a>(
    source: Source<'a>,
    t: &Thumb,
    ex: &dyn Executor,
) -> Result<(Cow<'a, Image>, ThumbnailPlan), Error> {
    let fail_on = |l: &Load| Load {
        fail_on: t.fail_on,
        shrink: 1,
        autorotate: false,
        ..l.clone()
    };
    let image = match source {
        Source::Encoded(Format::Jpeg, bytes, l) => {
            let (w, h, meta) = codecs::jpeg_header(bytes)?;
            let p = plan::plan(&request(t, w, h, meta.orientation, &JPEG_SHRINKS))?;
            let img = codecs::jpeg_decode(bytes, p.load_shrink as u8, &fail_on(l), ex)?;
            return Ok((Cow::Owned(img), p));
        }
        Source::Encoded(format, bytes, l) => {
            Cow::Owned(codecs::decode(format, bytes, &fail_on(l), ex)?)
        }
        Source::Decoded(img) => Cow::Borrowed(img),
    };
    let p = plan::plan(&request(
        t,
        image.width(),
        image.height(),
        image.meta.orientation,
        &[],
    ))?;
    Ok((image, p))
}

fn grey(img: &Image) -> bool {
    matches!(
        img.interpretation,
        Interpretation::BW | Interpretation::Grey16
    ) || img.bands() <= 2
}

/// The space the resize runs in: 8-bit sRGB or b-w, or scRGB for `linear` colour images.
fn processing_space(img: &Image, linear: bool) -> Interpretation {
    match (grey(img), linear) {
        (true, _) => Interpretation::BW,
        (false, true) => Interpretation::Scrgb,
        (false, false) => Interpretation::Srgb,
    }
}

fn to_space<'a>(
    img: Cow<'a, Image>,
    target: Interpretation,
    ex: &dyn Executor,
) -> Result<Cow<'a, Image>, Error> {
    let is_8bit = img.format() == BandFormat::Uchar;
    let done = match target {
        Interpretation::Scrgb => img.interpretation == target,
        _ => img.interpretation == target && is_8bit,
    };
    if done {
        return Ok(img);
    }
    let source = match img.interpretation {
        Interpretation::Multiband if grey(&img) => Interpretation::BW,
        Interpretation::Multiband => Interpretation::Srgb,
        other => other,
    };
    Ok(Cow::Owned(pixels::colourspace(&img, source, target, ex)?))
}

/// Runs the pipeline.
pub(crate) fn thumbnail(source: Source<'_>, t: &Thumb, ex: &dyn Executor) -> Result<Image, Error> {
    let (loaded, p) = load(source, t, ex)?;
    let space = processing_space(&loaded, t.linear);
    let work = to_space(loaded, space, ex)?;
    let mut resized = plan::thumbnail_resize(&work, &p, PIXEL_LIMIT, ex)?;
    if p.rotate != 1 {
        resized.meta.orientation = Some(p.rotate);
        resized = geometry::autorot(&resized)?.0;
    }
    let cropped = match (p.crop, t.crop) {
        (None, _) => resized,
        (Some(r), Interesting::Centre | Interesting::Low | Interesting::High) => {
            plan::extract(&resized, r)?
        }
        (Some(r), smart) => geometry::smartcrop(&resized, r.width as i32, r.height as i32, smart)?,
    };
    let out_space = if grey(&cropped) {
        Interpretation::BW
    } else {
        Interpretation::Srgb
    };
    Ok(to_space(Cow::Owned(cropped), out_space, ex)?.into_owned())
}
