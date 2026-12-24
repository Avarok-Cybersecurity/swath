//! Codec adapters: sniffing and decoding through swath-codecs and swath-jpeg.
use swath_codecs as codecs;
use swath_core::image::Metadata;
use swath_core::{Error, Executor, Image, Pixels};
use swath_jpeg::dec;

use super::resample::PIXEL_LIMIT;
use crate::foreign::{Format, Load};
use crate::ops::{FailOn, ResizeOptions};

pub(crate) use super::encode::{encode, jpeg_planes, jpeg_rows};

/// Ancillary bytes (ICC, text, EXIF) a PNG may carry unless `unlimited` is set: 64 MiB.
const METADATA_LIMIT: usize = 64 << 20;

/// What the signature of some bytes says.
pub(crate) enum Sniffed {
    /// A format swath reads.
    Known(Format),
    /// A format swath recognises but does not read; the reason, for the error buffer.
    Unsupported(Error),
    /// Not an image format swath knows.
    Unknown,
}

/// The format of encoded bytes, from their signature.
pub(crate) fn sniff(bytes: &[u8]) -> Sniffed {
    match codecs::sniff(bytes) {
        Some(codecs::Format::Jpeg) => Sniffed::Known(Format::Jpeg),
        Some(codecs::Format::Png) => Sniffed::Known(Format::Png),
        Some(codecs::Format::Webp) => Sniffed::Known(Format::Webp),
        Some(_) => Sniffed::Unsupported(
            codecs::sniff_supported(bytes)
                .err()
                .unwrap_or_else(|| Error::new("VipsForeignLoad", "format not supported by swath")),
        ),
        None => Sniffed::Unknown,
    }
}

fn limit(unlimited: bool) -> u64 {
    if unlimited {
        u64::MAX
    } else {
        PIXEL_LIMIT
    }
}

fn jpeg_fail_on(f: FailOn) -> dec::FailOn {
    match f {
        FailOn::None => dec::FailOn::None,
        FailOn::Truncated => dec::FailOn::Truncated,
        FailOn::Error => dec::FailOn::Error,
        FailOn::Warning => dec::FailOn::Warning,
    }
}

fn codecs_fail_on(f: FailOn) -> codecs::FailOn {
    match f {
        FailOn::None => codecs::FailOn::None,
        FailOn::Truncated => codecs::FailOn::Truncated,
        FailOn::Error => codecs::FailOn::Error,
        FailOn::Warning => codecs::FailOn::Warning,
    }
}

/// A decoded JPEG as an image.
pub(crate) fn jpeg_image(d: dec::Decoded) -> Result<Image, Error> {
    let mut image = Image::new(
        d.width,
        d.height,
        d.bands,
        d.interpretation,
        Pixels::U8(d.pixels),
    )?;
    image.meta = d.meta;
    Ok(image)
}

/// The JPEG header (size, orientation) without decoding.
pub(crate) fn jpeg_header(bytes: &[u8]) -> Result<(u32, u32, Metadata), Error> {
    let h = dec::read_header(bytes)?;
    Ok((h.width, h.height, h.meta))
}

fn jpeg_options(scale_denom: u8, load: &Load) -> dec::DecodeOptions {
    dec::DecodeOptions {
        scale_denom,
        pixel_limit: limit(load.unlimited),
        fail_on: jpeg_fail_on(load.fail_on),
    }
}

/// Decodes a JPEG at `1 / scale_denom` size.
pub(crate) fn jpeg_decode(
    bytes: &[u8],
    scale_denom: u8,
    load: &Load,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    jpeg_image(dec::decode(bytes, &jpeg_options(scale_denom, load), ex)?)
}

/// Decodes a JPEG at `1 / scale_denom` size up to its sample planes (every decoding error is
/// raised here); the rows are computed when read.
pub(crate) fn jpeg_planar(
    bytes: &[u8],
    scale_denom: u8,
    load: &Load,
    ex: &dyn Executor,
) -> Result<dec::Planar, Error> {
    dec::decode_planar(bytes, &jpeg_options(scale_denom, load), ex)
}

/// Decodes `bytes` as `format` (before autorotation, which the caller applies).
pub(crate) fn decode(
    format: Format,
    bytes: &[u8],
    load: &Load,
    ex: &dyn Executor,
) -> Result<Image, Error> {
    match format {
        Format::Jpeg => jpeg_decode(bytes, load.shrink as u8, load, ex),
        Format::Png => {
            let opts = codecs::PngloadOptions {
                fail_on: codecs_fail_on(load.fail_on),
                max_pixels: limit(load.unlimited),
                max_metadata_bytes: if load.unlimited {
                    usize::MAX
                } else {
                    METADATA_LIMIT
                },
            };
            Ok(codecs::png_load(bytes, &opts)?.image)
        }
        Format::Webp => {
            let opts = codecs::WebploadOptions {
                page: load.page.max(0) as u32,
                n: load.n,
                scale: load.scale,
                max_pixels: PIXEL_LIMIT,
            };
            let loaded = codecs::webp_load(bytes, &opts)?;
            match loaded.scaled_size {
                None => Ok(loaded.image),
                Some((w, h)) => scale_to(&loaded.image, w, h, ex),
            }
        }
    }
}

/// Resizes to exactly `w × h` with the reference's `resize` defaults (WebP scaled decoding).
fn scale_to(img: &Image, w: u32, h: u32, ex: &dyn Executor) -> Result<Image, Error> {
    let d = ResizeOptions::default();
    let (hs, vs) = (
        f64::from(w) / f64::from(img.width()),
        f64::from(h) / f64::from(img.height()),
    );
    super::resample::resize(img, hs, vs, d.kernel, d.gap, ex)
}
