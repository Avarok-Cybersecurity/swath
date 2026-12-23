//! thumbnail, thumbnail_buffer, thumbnail_image.
use super::check::{optional, or, required};
use super::{
    FailOn, Intent, Interesting, Size, ThumbnailBufferOptions, ThumbnailImageOptions,
    ThumbnailOptions,
};
use crate::backend::thumbnail::{self as be, Source, Thumb};
use crate::errbuf;
use crate::error::Error;
use crate::foreign::{self, Failed};
use crate::pool::ThreadPool;
use crate::{Result, VipsImage};

const MAX_SIZE: i32 = 100_000_000;

/// The settings every thumbnail form shares. `height: None` means a `width × width` box (the
/// reference's behaviour when the height is not given).
#[allow(clippy::too_many_arguments)]
fn thumb(
    op: &str,
    width: i32,
    height: Option<i32>,
    size: Size,
    no_rotate: bool,
    crop: Interesting,
    linear: bool,
    fail_on: FailOn,
    intent: Intent,
) -> std::result::Result<Thumb, Failed> {
    required(op, "width", width, 1, MAX_SIZE)?;
    let default_height = ThumbnailOptions::default().height;
    let height = height.map(|h| optional(h, 1, MAX_SIZE, default_height));
    let _ = intent; // accepted: swath does no ICC transforms
    Ok(Thumb {
        width,
        height: height.unwrap_or(width),
        size,
        no_rotate,
        crop,
        linear,
        fail_on,
    })
}

/// Runs the pipeline on the current pool; a failure's text goes to the error buffer.
fn pipeline(source: Source<'_>, t: &Thumb) -> std::result::Result<VipsImage, Failed> {
    be::thumbnail(source, t, &ThreadPool::current())
        .map(VipsImage::from)
        .map_err(|e| {
            errbuf::push_core(&e);
            Failed
        })
}

macro_rules! thumb_from {
    ($op:expr, $width:expr, $o:expr) => {
        thumb(
            $op,
            $width,
            Some($o.height),
            $o.size,
            $o.no_rotate,
            $o.crop,
            $o.linear,
            $o.fail_on,
            $o.intent,
        )
    };
}

fn plain(op: &str, width: i32) -> std::result::Result<Thumb, Failed> {
    let d = ThumbnailOptions::default();
    thumb(
        op,
        width,
        None,
        d.size,
        d.no_rotate,
        d.crop,
        d.linear,
        d.fail_on,
        d.intent,
    )
}

/// Thumbnails a file into a `width × width` box, with shrink-on-load and autorotation.
pub fn thumbnail(filename: &str, width: i32) -> Result<VipsImage> {
    let e = Error::ThumbnailError;
    let t = plain("thumbnail", width).map_err(or(e))?;
    let open = foreign::open_file(filename).map_err(or(e))?;
    pipeline(Source::Encoded(open.format, &open.bytes, &open.load), &t).map_err(or(e))
}

/// Thumbnails a file into `width × thumbnail_options.height`. The height defaults to 1 (D1).
pub fn thumbnail_with_opts(
    filename: &str,
    width: i32,
    thumbnail_options: &ThumbnailOptions,
) -> Result<VipsImage> {
    let e = Error::ThumbnailError;
    let t = thumb_from!("thumbnail", width, thumbnail_options).map_err(or(e))?;
    let open = foreign::open_file(filename).map_err(or(e))?;
    pipeline(Source::Encoded(open.format, &open.bytes, &open.load), &t).map_err(or(e))
}

/// Thumbnails encoded bytes into a `width × width` box.
pub fn thumbnail_buffer(buffer: &[u8], width: i32) -> Result<VipsImage> {
    let e = Error::ThumbnailBufferError;
    let t = plain("thumbnail_buffer", width).map_err(or(e))?;
    let (format, load) = foreign::open_buffer(buffer, "").map_err(or(e))?;
    pipeline(Source::Encoded(format, buffer, &load), &t).map_err(or(e))
}

/// Thumbnails encoded bytes with options; `option_string` goes to the loader.
pub fn thumbnail_buffer_with_opts(
    buffer: &[u8],
    width: i32,
    thumbnail_buffer_options: &ThumbnailBufferOptions,
) -> Result<VipsImage> {
    let e = Error::ThumbnailBufferError;
    let o = thumbnail_buffer_options;
    let t = thumb_from!("thumbnail_buffer", width, o).map_err(or(e))?;
    let (format, load) =
        foreign::open_buffer(buffer, o.option_string.as_deref().unwrap_or("")).map_err(or(e))?;
    pipeline(Source::Encoded(format, buffer, &load), &t).map_err(or(e))
}

/// Thumbnails decoded pixels (no shrink-on-load) into a `width × width` box.
pub fn thumbnail_image(inp: &VipsImage, width: i32) -> Result<VipsImage> {
    let e = Error::ThumbnailImageError;
    let t = plain("thumbnail_image", width).map_err(or(e))?;
    pipeline(Source::Decoded(inp.as_image()), &t).map_err(or(e))
}

/// Thumbnails decoded pixels with options.
pub fn thumbnail_image_with_opts(
    inp: &VipsImage,
    width: i32,
    thumbnail_image_options: &ThumbnailImageOptions,
) -> Result<VipsImage> {
    let e = Error::ThumbnailImageError;
    let t = thumb_from!("thumbnail_image", width, thumbnail_image_options).map_err(or(e))?;
    pipeline(Source::Decoded(inp.as_image()), &t).map_err(or(e))
}
